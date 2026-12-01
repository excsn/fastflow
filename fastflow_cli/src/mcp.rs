//! `fastflow mcp`: a Model Context Protocol server over stdin and stdout. Each line is one
//! JSON-RPC message. Recording, rendering and cancelling go to the app through its socket.
//! Diagrams and slices are read and written here, so they work without the app.

use std::io::{self, BufRead, Write};

use fastflow_core::slices::Slices;
use fastflow_daemon::protocol::{Request, Response};
use fastflow_render::job;
use serde_json::{Value, json};

const PROTOCOL_VERSION: &str = "2025-06-18";

const INSTRUCTIONS: &str = "fastflow records the screen and renders a paced, framed demo video. \
A recording has an id such as 2026-11-30-211844. Slice times are source seconds, the axis the \
diagram tool prints. An output plays its slices in order. Render queues work in the app, one job \
at a time; status shows progress and cancel stops queued or running jobs.";

pub trait Backend {
  fn ask(&self, request: Request) -> Result<Response, String>;
  fn diagram(&self, id: &str, cols: usize) -> Result<String, String>;
  /// The recording's length in source seconds and its slices.
  fn slices(&self, id: &str) -> Result<(f64, Slices), String>;
  fn save_slices(&self, id: &str, slices: &Slices) -> Result<(), String>;
}

/// The running app and the recordings folder.
pub struct App;

impl Backend for App {
  fn ask(&self, request: Request) -> Result<Response, String> {
    super::ask(request)
  }

  fn diagram(&self, id: &str, cols: usize) -> Result<String, String> {
    super::diagram_text(id, cols)
  }

  fn slices(&self, id: &str) -> Result<(f64, Slices), String> {
    let dir = super::resolve(id)?;
    Ok((job::duration(&dir)?, job::load_slices(&dir)?))
  }

  fn save_slices(&self, id: &str, slices: &Slices) -> Result<(), String> {
    job::save_slices(&super::resolve(id)?, slices)
  }
}

pub fn serve(backend: &dyn Backend) -> Result<(), String> {
  let stdin = io::stdin();
  let mut stdout = io::stdout();
  for line in stdin.lock().lines() {
    let line = line.map_err(|e| e.to_string())?;
    if line.trim().is_empty() {
      continue;
    }
    if let Some(reply) = handle(backend, &line) {
      writeln!(stdout, "{reply}").map_err(|e| e.to_string())?;
      stdout.flush().map_err(|e| e.to_string())?;
    }
  }
  Ok(())
}

/// The reply to one message. A notification gets `None`.
pub fn handle(backend: &dyn Backend, line: &str) -> Option<Value> {
  let msg: Value = match serde_json::from_str(line) {
    Ok(v) => v,
    Err(e) => return Some(error(Value::Null, -32700, &format!("parse error: {e}"))),
  };
  let id = msg.get("id").cloned()?;
  let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
  let params = msg.get("params").cloned().unwrap_or(Value::Null);
  let result = match method {
    "initialize" => json!({
      "protocolVersion": params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or(PROTOCOL_VERSION),
      "capabilities": { "tools": {} },
      "serverInfo": { "name": "fastflow", "version": env!("CARGO_PKG_VERSION") },
      "instructions": INSTRUCTIONS,
    }),
    "ping" => json!({}),
    "tools/list" => json!({ "tools": tools() }),
    "tools/call" => {
      let name = params.get("name").and_then(Value::as_str).unwrap_or("");
      let args = params.get("arguments").cloned().unwrap_or(json!({}));
      match call(backend, name, &args) {
        Ok(text) => json!({ "content": [{ "type": "text", "text": text }] }),
        Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
      }
    }
    other => return Some(error(id, -32601, &format!("unknown method {other}"))),
  };
  Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn error(id: Value, code: i64, message: &str) -> Value {
  json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
  json!({
    "name": name,
    "description": description,
    "inputSchema": { "type": "object", "properties": properties, "required": required },
  })
}

fn tools() -> Vec<Value> {
  let id = json!({ "type": "string", "description": "a recording id, such as 2026-11-30-211844" });
  let output =
    json!({ "type": "string", "description": "an output name from the recording's slices" });
  vec![
    tool(
      "start_recording",
      "Start recording the screen. Returns the new recording's id.",
      json!({}),
      &[],
    ),
    tool(
      "stop_recording",
      "Stop recording. The app prepares the preview and opens Compose. Nothing renders until render is called.",
      json!({}),
      &[],
    ),
    tool(
      "status",
      "What is recording, the job rendering with its progress from 0 to 1, the queued jobs and the last finished job.",
      json!({}),
      &[],
    ),
    tool(
      "list_recordings",
      "The newest recordings, each with whether it is rendered or still recording.",
      json!({ "limit": { "type": "integer", "minimum": 1, "description": "default 5" } }),
      &[],
    ),
    tool(
      "render",
      "Queue a render of a recording in the app: every output of its slices or the one named. Returns at once; follow it with status.",
      json!({ "id": id, "output": output }),
      &["id"],
    ),
    tool(
      "cancel",
      "Cancel jobs in the app. With no id every queued and running job. With id that recording's jobs. With id and output only that render. Returns the jobs cancelled.",
      json!({ "id": id, "output": output }),
      &[],
    ),
    tool(
      "diagram",
      "A text diagram of what pacing and the camera decided for a recording, on the source-seconds axis slices use.",
      json!({ "id": id, "cols": { "type": "integer", "minimum": 20, "description": "width in characters, default 100" } }),
      &["id"],
    ),
    tool(
      "get_slices",
      "A recording's length in source seconds and its slices and outputs, as set_slices takes them.",
      json!({ "id": id }),
      &["id"],
    ),
    tool(
      "set_slices",
      "Replace a recording's slices and outputs. `slices` is {\"slice\": {name: {\"from\": s, \"to\": s}}, \"output\": [{\"name\", \"format\": mp4|gif|webp, \"slices\": [names in play order], \"width\", \"fps\", \"colors\", \"quality\", \"dissolve_ms\"}]}. An output with no slices plays the whole recording. Validated against the recording's length before writing.",
      json!({ "id": id, "slices": { "type": "object" } }),
      &["id", "slices"],
    ),
    tool(
      "screenshot_window",
      "Write a PNG of the largest on-screen window of an app. With size the window is centred on an opaque canvas of that many pixels.",
      json!({
        "app": { "type": "string", "description": "an application name or bundle identifier" },
        "out": { "type": "string", "description": "an absolute path for the PNG" },
        "size": { "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2 },
        "background": { "type": "string", "description": "#rrggbb, the canvas colour" },
      }),
      &["app", "out"],
    ),
  ]
}

fn call(backend: &dyn Backend, name: &str, args: &Value) -> Result<String, String> {
  let text = |v: &Value| serde_json::to_string_pretty(v).map_err(|e| e.to_string());
  match name {
    "start_recording" => backend
      .ask(Request::Start)
      .and_then(|r| text(&json!({ "id": r.id }))),
    "stop_recording" => backend
      .ask(Request::Stop)
      .and_then(|r| text(&json!({ "id": r.id }))),
    "status" => backend
      .ask(Request::Status)
      .and_then(|r| text(&json!(r.status.unwrap_or_default()))),
    "list_recordings" => {
      let limit = opt_u64(args, "limit")?.unwrap_or(5) as usize;
      backend
        .ask(Request::List { limit })
        .and_then(|r| text(&json!(r.recordings.unwrap_or_default())))
    }
    "render" => backend
      .ask(Request::Render {
        id: required(args, "id")?,
        output: opt_str(args, "output")?,
      })
      .and_then(|r| text(&json!({ "queued": r.id }))),
    "cancel" => {
      let id = opt_str(args, "id")?;
      let output = opt_str(args, "output")?;
      if id.is_none() && output.is_some() {
        return Err("output needs an id".into());
      }
      backend
        .ask(Request::Cancel { id, output })
        .and_then(|r| text(&json!({ "cancelled": r.cancelled.unwrap_or_default() })))
    }
    "diagram" => {
      let cols = opt_u64(args, "cols")?.unwrap_or(100) as usize;
      backend.diagram(&required(args, "id")?, cols)
    }
    "get_slices" => {
      let (duration, slices) = backend.slices(&required(args, "id")?)?;
      text(&json!({ "duration": duration, "slices": slices }))
    }
    "set_slices" => {
      let id = required(args, "id")?;
      let value = args.get("slices").cloned().ok_or("slices is required")?;
      let slices: Slices = serde_json::from_value(value).map_err(|e| format!("slices: {e}"))?;
      backend.save_slices(&id, &slices)?;
      Ok(format!(
        "saved {} slices and {} outputs",
        slices.slices.len(),
        slices.outputs.len()
      ))
    }
    "screenshot_window" => {
      let size = match args.get("size") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
          serde_json::from_value::<[u32; 2]>(v.clone())
            .map_err(|_| "size is [width, height] in pixels")?,
        ),
      };
      let out = required(args, "out")?;
      if !std::path::Path::new(&out).is_absolute() {
        return Err("out must be an absolute path".into());
      }
      backend
        .ask(Request::Shot {
          app: required(args, "app")?,
          out,
          size,
          background: opt_str(args, "background")?,
        })
        .and_then(|r| text(&json!(r.shot)))
    }
    other => Err(format!("unknown tool {other}")),
  }
}

fn opt_str(args: &Value, key: &str) -> Result<Option<String>, String> {
  match args.get(key) {
    None | Some(Value::Null) => Ok(None),
    Some(Value::String(s)) => Ok(Some(s.clone())),
    Some(_) => Err(format!("{key} must be a string")),
  }
}

fn required(args: &Value, key: &str) -> Result<String, String> {
  opt_str(args, key)?.ok_or_else(|| format!("{key} is required"))
}

fn opt_u64(args: &Value, key: &str) -> Result<Option<u64>, String> {
  match args.get(key) {
    None | Some(Value::Null) => Ok(None),
    Some(v) => v
      .as_u64()
      .map(Some)
      .ok_or_else(|| format!("{key} must be a whole number")),
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::cell::RefCell;

  #[derive(Default)]
  struct Fake {
    asked: RefCell<Vec<Request>>,
    saved: RefCell<Option<Slices>>,
  }

  impl Backend for Fake {
    fn ask(&self, request: Request) -> Result<Response, String> {
      self.asked.borrow_mut().push(request.clone());
      match request {
        Request::Cancel { .. } => Ok(Response {
          cancelled: Some(vec![fastflow_daemon::protocol::Job::render("a", None)]),
          ..Response::ok()
        }),
        Request::Render { id, .. } => Ok(Response::with_id(id)),
        _ => Err("the app is not running".into()),
      }
    }

    fn diagram(&self, id: &str, cols: usize) -> Result<String, String> {
      Ok(format!("{id} {cols}"))
    }

    fn slices(&self, _id: &str) -> Result<(f64, Slices), String> {
      Ok((12.5, Slices::implicit(12.5)))
    }

    fn save_slices(&self, _id: &str, slices: &Slices) -> Result<(), String> {
      *self.saved.borrow_mut() = Some(slices.clone());
      Ok(())
    }
  }

  fn send(fake: &Fake, msg: Value) -> Option<Value> {
    handle(fake, &msg.to_string())
  }

  fn call_tool(fake: &Fake, name: &str, args: Value) -> Value {
    send(
      fake,
      json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":name,"arguments":args}}),
    )
    .unwrap()["result"]
      .clone()
  }

  #[test]
  fn initialize_echoes_the_client_version_and_offers_tools() {
    let r = send(
      &Fake::default(),
      json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}),
    )
    .unwrap();
    assert_eq!(r["id"], 1);
    assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
    assert!(r["result"]["capabilities"]["tools"].is_object());
    assert_eq!(r["result"]["serverInfo"]["name"], "fastflow");
  }

  #[test]
  fn notifications_get_no_reply_and_unknown_methods_an_error() {
    let fake = Fake::default();
    assert!(
      send(
        &fake,
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
      )
      .is_none()
    );
    let r = send(
      &fake,
      json!({"jsonrpc":"2.0","id":"x","method":"resources/list"}),
    )
    .unwrap();
    assert_eq!(r["id"], "x");
    assert_eq!(r["error"]["code"], -32601);
    let r = handle(&fake, "{not json").unwrap();
    assert_eq!(r["error"]["code"], -32700);
  }

  #[test]
  fn every_listed_tool_has_an_object_schema_and_a_handler() {
    let fake = Fake::default();
    let r = send(&fake, json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
    let tools = r["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 10);
    for t in tools {
      let name = t["name"].as_str().unwrap();
      assert_eq!(t["inputSchema"]["type"], "object", "{name}");
      let result = call_tool(&fake, name, json!({}));
      let said = result["content"][0]["text"].as_str().unwrap();
      assert!(!said.starts_with("unknown tool"), "{name}: {said}");
    }
  }

  #[test]
  fn tools_send_the_matching_request() {
    let fake = Fake::default();
    call_tool(&fake, "render", json!({"id":"a","output":"demo"}));
    let r = call_tool(&fake, "cancel", json!({"id":"a"}));
    assert!(r.get("isError").is_none(), "{r}");
    assert!(r["content"][0]["text"].as_str().unwrap().contains("\"a\""));
    assert_eq!(
      *fake.asked.borrow(),
      vec![
        Request::Render {
          id: "a".into(),
          output: Some("demo".into())
        },
        Request::Cancel {
          id: Some("a".into()),
          output: None
        },
      ]
    );
  }

  #[test]
  fn tool_failures_are_results_marked_as_errors() {
    let fake = Fake::default();
    let r = call_tool(&fake, "status", json!({}));
    assert_eq!(r["isError"], true);
    assert_eq!(r["content"][0]["text"], "the app is not running");
    let r = call_tool(&fake, "render", json!({}));
    assert_eq!(r["content"][0]["text"], "id is required");
    let r = call_tool(&fake, "cancel", json!({"output":"demo"}));
    assert_eq!(r["content"][0]["text"], "output needs an id");
    let r = call_tool(
      &fake,
      "screenshot_window",
      json!({"app":"X","out":"rel.png"}),
    );
    assert_eq!(r["content"][0]["text"], "out must be an absolute path");
    assert!(
      fake.asked.borrow().len() == 1,
      "only status reached the app"
    );
  }

  #[test]
  fn slices_round_trip_through_json() {
    let fake = Fake::default();
    let got = call_tool(&fake, "get_slices", json!({"id":"a"}));
    let body: Value = serde_json::from_str(got["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(body["duration"], 12.5);
    assert_eq!(body["slices"]["output"][0]["name"], "render");
    let r = call_tool(
      &fake,
      "set_slices",
      json!({"id":"a","slices":{
        "slice":{"intro":{"from":0.0,"to":4.0}},
        "output":[{"name":"clip","format":"gif","slices":["intro"]}]
      }}),
    );
    assert!(r.get("isError").is_none(), "{r}");
    let saved = fake.saved.borrow().clone().unwrap();
    assert_eq!(saved.outputs[0].slices, vec!["intro".to_string()]);
    let r = call_tool(&fake, "set_slices", json!({"id":"a","slices":{"bogus":1}}));
    assert_eq!(r["isError"], true);
  }
}
