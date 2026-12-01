//! One render at a time on a worker thread.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use fastflow_core::cancel::Cancel;

use crate::protocol::{Finished, Job, Rendering, Task};

/// Runs a job and returns the file it wrote. Progress is reported from 0 to 1. The job stops
/// early with an error once `Cancel` is set.
pub type Runner =
  Box<dyn FnMut(&Job, &mut dyn FnMut(f64), &Cancel) -> Result<String, String> + Send>;
pub type OnDone = Box<dyn Fn(&Finished) + Send>;

#[derive(Debug, Clone, Default)]
pub struct QueueStatus {
  pub rendering: Option<Rendering>,
  pub queued: VecDeque<Job>,
  pub last: Option<Finished>,
}

#[derive(Default)]
struct State {
  status: QueueStatus,
  running: Option<Cancel>,
}

#[derive(Default)]
struct Shared {
  state: Mutex<State>,
  wake: Condvar,
}

pub struct RenderQueue {
  shared: Arc<Shared>,
}

impl RenderQueue {
  pub fn start(mut runner: Runner, on_done: OnDone) -> RenderQueue {
    let shared = Arc::new(Shared::default());
    let worker = Arc::clone(&shared);
    thread::spawn(move || {
      loop {
        let (job, cancel) = {
          let mut s = worker.state.lock().unwrap();
          let job = loop {
            match s.status.queued.pop_front() {
              Some(job) => break job,
              None => s = worker.wake.wait(s).unwrap(),
            }
          };
          let cancel = Cancel::new();
          s.status.rendering = Some(Rendering {
            job: job.clone(),
            progress: 0.0,
          });
          s.running = Some(cancel.clone());
          (job, cancel)
        };
        let progress_state = Arc::clone(&worker);
        let result = runner(
          &job,
          &mut |p| {
            if let Some(r) = progress_state
              .state
              .lock()
              .unwrap()
              .status
              .rendering
              .as_mut()
            {
              r.progress = p;
            }
          },
          &cancel,
        );
        let finished = Finished {
          job,
          cancelled: cancel.is_cancelled() && result.is_err(),
          result,
        };
        {
          let mut s = worker.state.lock().unwrap();
          s.status.rendering = None;
          s.running = None;
          s.status.last = Some(finished.clone());
        }
        on_done(&finished);
      }
    });
    RenderQueue { shared }
  }

  /// A job already waiting is not queued twice, nor a prepare that is running. A prepare goes
  /// ahead of every queued render, so a preview never waits for renders queued before it.
  pub fn push(&mut self, job: Job) {
    let mut s = self.shared.state.lock().unwrap();
    let running = s.status.rendering.as_ref().map(|r| &r.job);
    if s.status.queued.contains(&job) || (job.task == Task::Prepare && running == Some(&job)) {
      return;
    }
    let at = match job.task {
      Task::Prepare => s
        .status
        .queued
        .iter()
        .position(|j| j.task != Task::Prepare)
        .unwrap_or(s.status.queued.len()),
      Task::Render => s.status.queued.len(),
    };
    s.status.queued.insert(at, job);
    self.shared.wake.notify_one();
  }

  /// Drops every queued job `pick` selects and stops the running one if it selects that too.
  /// Returns the jobs it dropped or stopped, the running one first.
  pub fn cancel(&mut self, pick: impl Fn(&Job) -> bool) -> Vec<Job> {
    let mut s = self.shared.state.lock().unwrap();
    let mut cancelled = Vec::new();
    if let (Some(r), Some(c)) = (&s.status.rendering, &s.running)
      && pick(&r.job)
      && !c.is_cancelled()
    {
      c.cancel();
      cancelled.push(r.job.clone());
    }
    s.status.queued.retain(|j| {
      let keep = !pick(j);
      if !keep {
        cancelled.push(j.clone());
      }
      keep
    });
    cancelled
  }

  pub fn status(&self) -> QueueStatus {
    self.shared.state.lock().unwrap().status.clone()
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use fibre::mpsc;
  use std::time::Duration;

  #[test]
  fn renders_in_order_and_reports_each() {
    let (done_tx, done_rx) = mpsc::bounded(2);
    let mut q = RenderQueue::start(
      Box::new(|job, progress, _cancel| {
        progress(0.5);
        if job.id == "bad" {
          Err("broken".into())
        } else {
          Ok(format!("{}/render.mp4", job.id))
        }
      }),
      Box::new(move |f| done_tx.send(f.clone()).unwrap()),
    );
    q.push(Job::render("a", None));
    q.push(Job::render("bad", None));
    let first = done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let second = done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(first.result, Ok("a/render.mp4".into()));
    assert_eq!(second.result, Err("broken".into()));
    assert_eq!(q.status().last, Some(second));
  }

  /// A runner that holds its first job until `release` is sent, recording every job it starts.
  fn gated() -> (Runner, mpsc::BoundedSyncSender<()>, Arc<Mutex<Vec<Job>>>) {
    let (release_tx, release_rx) = mpsc::bounded::<()>(1);
    let started = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&started);
    let mut first = true;
    let runner: Runner = Box::new(move |job, _progress, _cancel| {
      seen.lock().unwrap().push(job.clone());
      if std::mem::take(&mut first) {
        let _ = release_rx.recv_timeout(Duration::from_secs(5));
      }
      Ok(job.id.clone())
    });
    (runner, release_tx, started)
  }

  fn wait_for_running(q: &RenderQueue) {
    for _ in 0..500 {
      if q.status().rendering.is_some() {
        return;
      }
      std::thread::sleep(Duration::from_millis(2));
    }
    panic!("the first job never started");
  }

  fn collect(done_rx: &mpsc::BoundedSyncReceiver<Finished>, n: usize) -> Vec<Job> {
    (0..n)
      .map(|_| done_rx.recv_timeout(Duration::from_secs(5)).unwrap().job)
      .collect()
  }

  #[test]
  fn a_prepare_already_running_is_not_queued_again() {
    let (runner, release, started) = gated();
    let (done_tx, done_rx) = mpsc::bounded(4);
    let mut q = RenderQueue::start(runner, Box::new(move |f| done_tx.send(f.clone()).unwrap()));
    q.push(Job::prepare("a"));
    wait_for_running(&q);
    q.push(Job::prepare("a"));
    q.push(Job::render("b", None));
    release.send(()).unwrap();
    assert_eq!(
      collect(&done_rx, 2),
      vec![Job::prepare("a"), Job::render("b", None)]
    );
    assert_eq!(
      *started.lock().unwrap(),
      vec![Job::prepare("a"), Job::render("b", None)]
    );
  }

  #[test]
  fn prepares_run_before_queued_renders_in_the_order_pushed() {
    let (runner, release, _) = gated();
    let (done_tx, done_rx) = mpsc::bounded(8);
    let mut q = RenderQueue::start(runner, Box::new(move |f| done_tx.send(f.clone()).unwrap()));
    q.push(Job::render("first", None));
    wait_for_running(&q);
    q.push(Job::render("a", None));
    q.push(Job::prepare("p1"));
    q.push(Job::render("b", None));
    q.push(Job::prepare("p2"));
    assert_eq!(
      q.status().queued,
      vec![
        Job::prepare("p1"),
        Job::prepare("p2"),
        Job::render("a", None),
        Job::render("b", None),
      ]
    );
    release.send(()).unwrap();
    assert_eq!(
      collect(&done_rx, 5),
      vec![
        Job::render("first", None),
        Job::prepare("p1"),
        Job::prepare("p2"),
        Job::render("a", None),
        Job::render("b", None),
      ]
    );
  }

  #[test]
  fn a_cancel_drops_queued_jobs_and_stops_the_running_one() {
    let (done_tx, done_rx) = mpsc::bounded(8);
    let started = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&started);
    let mut q = RenderQueue::start(
      Box::new(move |job, _progress, cancel| {
        seen.lock().unwrap().push(job.clone());
        if job.id == "long" {
          for _ in 0..2500 {
            if cancel.is_cancelled() {
              return Err("cancelled".into());
            }
            std::thread::sleep(Duration::from_millis(2));
          }
        }
        Ok(job.id.clone())
      }),
      Box::new(move |f| done_tx.send(f.clone()).unwrap()),
    );
    q.push(Job::render("long", None));
    wait_for_running(&q);
    q.push(Job::render("a", Some("demo")));
    q.push(Job::render("a", Some("gif")));
    q.push(Job::render("b", None));
    assert_eq!(
      q.cancel(|j| j.selected_by(Some("a"), Some("demo"))),
      vec![Job::render("a", Some("demo"))]
    );
    assert_eq!(
      q.cancel(|j| j.selected_by(Some("long"), None)),
      vec![Job::render("long", None)]
    );
    let first = done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(first.job, Job::render("long", None));
    assert!(first.cancelled, "{first:?}");
    assert_eq!(first.result, Err("cancelled".into()));
    let rest = collect(&done_rx, 2);
    assert_eq!(
      rest,
      vec![Job::render("a", Some("gif")), Job::render("b", None)]
    );
    assert!(!q.status().last.unwrap().cancelled);
    assert_eq!(
      *started.lock().unwrap(),
      vec![
        Job::render("long", None),
        Job::render("a", Some("gif")),
        Job::render("b", None),
      ],
      "a cancelled queued job never starts"
    );
  }

  #[test]
  fn a_cancel_that_selects_nothing_changes_nothing() {
    let (runner, release, _) = gated();
    let (done_tx, done_rx) = mpsc::bounded(4);
    let mut q = RenderQueue::start(runner, Box::new(move |f| done_tx.send(f.clone()).unwrap()));
    q.push(Job::render("a", None));
    wait_for_running(&q);
    q.push(Job::render("b", None));
    assert!(q.cancel(|j| j.selected_by(Some("c"), None)).is_empty());
    release.send(()).unwrap();
    let done: Vec<bool> = (0..2)
      .map(|_| {
        done_rx
          .recv_timeout(Duration::from_secs(5))
          .unwrap()
          .cancelled
      })
      .collect();
    assert_eq!(done, vec![false, false]);
  }
}
