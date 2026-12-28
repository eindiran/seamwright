//! The MCP server, driven with plain JSON as a client sends it.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

struct Client {
    server: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
    last: u64,
    /// What came besides the answers.
    heard: Vec<Value>,
}

impl Client {
    fn start(more: &[&str]) -> (Self, Value) {
        let mut server = Command::new(env!("CARGO_BIN_EXE_seamwright"))
            .arg("mcp")
            .args(more)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the server starts");
        let mut client = Self {
            to: server.stdin.take(),
            from: BufReader::new(server.stdout.take().expect("a pipe")),
            server,
            last: 0,
            heard: Vec::new(),
        };
        let who = json!({"name": "test", "version": "1"});
        let hello = json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": who});
        let answer = client.ask("initialize", &hello);
        client.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        (client, answer["result"].clone())
    }

    fn send(&mut self, message: &Value) {
        let to = self.to.as_mut().expect("the input is open");
        writeln!(to, "{message}").expect("the server reads");
    }

    fn begin(&mut self, method: &str, params: &Value) -> u64 {
        self.last += 1;
        let id = self.last;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }

    fn ask(&mut self, method: &str, params: &Value) -> Value {
        let id = self.begin(method, params);
        loop {
            let mut line = String::new();
            let count = self.from.read_line(&mut line).expect("the output is text");
            assert!(count > 0, "the server ended without an answer");
            let answer: Value = serde_json::from_str(&line).expect("only the protocol is printed");
            if answer["id"] == id {
                return answer;
            }
            self.heard.push(answer);
        }
    }

    fn call(&mut self, tool: &str, arguments: &Value) -> Value {
        self.ask("tools/call", &json!({"name": tool, "arguments": arguments}))
    }

    /// The text of a tool's answer, and whether it is an error.
    fn told(&mut self, tool: &str, arguments: &Value) -> (String, bool) {
        let answer = self.call(tool, arguments);
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str();
        let text = text.unwrap_or_else(|| panic!("{tool} said {answer}"));
        (text.to_owned(), result["isError"] == true)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

fn example(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    root.canonicalize()
        .expect("the examples are there")
        .join(format!("{name}.star"))
}

/// Claude Code cuts the instructions and the description of a tool after 4096 characters.
#[test]
fn every_tool_says_what_it_takes() {
    let (mut client, hello) = Client::start(&[]);
    assert_eq!(hello["serverInfo"]["name"], "seamwright");
    let instructions = hello["instructions"].as_str().unwrap();
    assert!(instructions.len() < 4096, "{}", instructions.len());
    let answer = client.ask("tools/list", &json!({}));
    let tools = answer["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for name in &names {
        assert!(instructions.contains(name), "the instructions name {name}");
    }
    assert_eq!(names.len(), 7, "{names:?}");
    let skill = include_str!("../../../skills/seamwright/SKILL.md");
    let is_tool = |word: &&str| {
        word.ends_with("_design") || word.starts_with("read_") || word.starts_with("shop_")
    };
    for word in skill.split('`').filter(is_tool) {
        assert!(names.contains(&word), "the skill names {word}");
    }
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        // What writes a file waits behind a film in some clients.
        let writes = ["export_design", "film_design", "shop_for_designs"].contains(&name);
        assert_eq!(tool["annotations"]["readOnlyHint"], !writes, "{name}");
        let schema = &tool["inputSchema"];
        assert_eq!(schema["additionalProperties"], false, "{tool}");
        for (name, property) in schema["properties"].as_object().unwrap() {
            let has_text = property["description"].is_string() || property["$ref"].is_string();
            assert!(has_text, "{}: {name} is {property}", tool["name"]);
        }
    }
}

/// Antigravity wants a version. Claude Code goes by the commit when there is none, and would take a
/// version that stays the same for no update.
#[test]
fn the_plugins_have_the_version_that_their_program_goes_by() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest = |path: &str| -> Value {
        let text = std::fs::read_to_string(root.join(path)).expect("a manifest");
        serde_json::from_str(&text).expect("valid JSON")
    };
    assert_eq!(
        manifest("plugin.json")["version"],
        env!("CARGO_PKG_VERSION")
    );
    let claude = manifest("claude/.claude-plugin/plugin.json");
    assert_eq!(claude["name"], "seamwright");
    assert_eq!(claude.get("version"), None);
}

#[test]
fn texts_can_be_read_without_the_repository() {
    let (mut client, _) = Client::start(&[]);
    let (page, _) = client.told("read_guide", &json!({}));
    assert!(page.contains("## A whole design"), "{page}");
    let (page, _) = client.told("read_guide", &json!({"page": "making"}));
    assert!(page.contains("--machine"), "{page}");
    for (kind, name, part) in [
        ("example", "dinosaur", "@blocks/toy.star"),
        ("blocks", "bag", "def "),
        ("style", "mono", "["),
        ("machine", "home", "reach"),
    ] {
        let (list, _) = client.told("read_built_in", &json!({"kind": kind}));
        assert!(list.contains(name), "{kind}: {list}");
        let (one, is_error) = client.told("read_built_in", &json!({"kind": kind, "name": name}));
        assert!(!is_error && one.contains(part), "{kind}: {one}");
    }
    let (why, is_error) = client.told("read_built_in", &json!({"kind": "example", "name": "hat"}));
    assert!(is_error && why.contains("There are bunny, "), "{why}");
}

#[test]
fn a_check_tells_errors_and_prints() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.star");
    std::fs::write(
        &file,
        "print('width', 3)\nrequire('w', 3 * cm, equals = 4 * cm)\n",
    )
    .unwrap();
    let (mut client, _) = Client::start(&[]);
    let (text, is_error) = client.told("check_design", &json!({"file": file}));
    assert!(!is_error, "a design with errors is a result: {text}");
    assert!(text.starts_with("printed: width 3\nerror["), "{text}");
    let folder_name = folder.path().display().to_string();
    assert!(text.contains("a.star:2:"), "{text}");
    assert!(!text.contains(&folder_name), "{text}");

    let (text, _) = client.told(
        "check_design",
        &json!({"file": example("pouch"), "lists": "never"}),
    );
    assert!(
        text.contains("pouch: ok") && !text.contains("Sew:"),
        "{text}"
    );
    let (text, _) = client.told(
        "check_design",
        &json!({"file": example("pouch"), "json": true}),
    );
    let report: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(report["ok"], true);
}

#[test]
fn a_wrong_call_is_told_what_is_wrong() {
    let (mut client, _) = Client::start(&[]);
    let skirt = example("skirt");
    for (arguments, part) in [
        (json!({"file": "skirt.star"}), "not an absolute path"),
        (
            json!({"file": "/nowhere/skirt.star"}),
            "/nowhere/skirt.star",
        ),
        (json!({"file": skirt, "sizes": ["XXS"]}), "There are 34, 36"),
        (
            json!({"file": skirt, "machine": "robot"}),
            "home, industrial",
        ),
    ] {
        let (why, is_error) = client.told("check_design", &arguments);
        assert!(is_error && why.contains(part), "{arguments}: {why}");
    }
    let answer = client.call("check_design", &json!({"file": skirt, "size": "M"}));
    let why = answer.to_string();
    assert!(why.contains("unknown field `size`"), "{why}");
}

#[test]
fn patterns_are_shown_and_written() {
    let folder = tempfile::tempdir().unwrap();
    let (mut client, _) = Client::start(&[]);
    let answer = client.call(
        "render_design",
        &json!({"file": example("bunny"), "pixels": 400}),
    );
    let picture = &answer["result"]["content"][1];
    assert_eq!(picture["mimeType"], "image/png");
    assert!(
        picture["data"].as_str().unwrap().starts_with("iVBORw0KGgo"),
        "a PNG"
    );

    let to = folder.path().join("patterns");
    let arguments =
        json!({"file": example("bunny"), "output_dir": to, "paper": "letter", "picture": true});
    let (said, _) = client.told("export_design", &arguments);
    let files: Vec<PathBuf> = said
        .lines()
        .filter_map(|line| line.strip_prefix("wrote ").map(PathBuf::from))
        .collect();
    assert_eq!(files.len(), 4, "{said}");
    assert!(files[2].ends_with("patterns/bunny.json"), "{said}");
    assert!(files[3].ends_with("patterns/bunny.png"), "{said}");
    assert!(files.iter().all(|f| f.is_file()), "{said}");
    assert!(files[1].ends_with("patterns/bunny-letter.pdf"), "{said}");

    // A shirt in sizes is taken in its base size, beside a bunny that has none.
    let both = json!([example("bunny"), example("shirt")]);
    let (said, _) = client.told(
        "shop_for_designs",
        &json!({"files": both, "output_dir": to}),
    );
    assert!(
        said.contains("  1. bunny\n  2. shirt, size M. Not counted: size XS, S, L, XL\n"),
        "{said}"
    );
    assert!(to.join("cutting-layout-a4.pdf").is_file(), "{said}");

    let wrong = folder.path().join("wrong.star");
    std::fs::write(&wrong, "require('w', 3 * cm, equals = 4 * cm)\n").unwrap();
    let both = json!([example("bunny"), wrong]);
    let (why, is_error) = client.told("shop_for_designs", &json!({"files": both}));
    assert!(is_error && why.contains("wrong.star:1:"), "{why}");
    let none = folder.path().join("none");
    let (why, is_error) = client.told("export_design", &json!({"file": wrong, "output_dir": none}));
    assert!(is_error && why.contains("wrong.star:1:"), "{why}");
    assert!(!none.exists());
}

/// A stand-in for Blender, which works until it is stopped.
fn endless_blender(folder: &Path) -> PathBuf {
    let started = folder.join("started");
    fake_blender(
        folder,
        &format!("echo $$ > {}\nexec sleep 60", started.display()),
    )
}

fn fake_blender(folder: &Path, script: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let program = folder.join("blender");
    std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).expect("a script");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
        .expect("it can be run");
    program
}

/// A client may give up on a call that says nothing for a minute.
#[test]
fn a_film_tells_how_far_it_is() {
    let folder = tempfile::tempdir().unwrap();
    // The ninth argument is the directory for the pictures.
    let script = r#"shift 9
echo "COUNT 3 0"
touch "$1/01.png"; sleep 2.5; touch "$1/02.png"; sleep 1.5; touch "$1/finished.png""#;
    let blender = fake_blender(folder.path(), script);
    let (mut client, _) = Client::start(&["--blender", blender.to_str().unwrap()]);
    let arguments = json!({"file": example("pouch"), "output_dir": folder.path().join("film")});
    let answer = client.ask(
        "tools/call",
        &json!({"name": "film_design", "arguments": arguments, "_meta": {"progressToken": "film"}}),
    );
    assert_ne!(answer["result"]["isError"], true, "{answer}");
    let told: Vec<&Value> = client
        .heard
        .iter()
        .filter(|m| m["method"] == "notifications/progress")
        .map(|m| &m["params"])
        .collect();
    let done: Vec<f64> = told
        .iter()
        .map(|p| p["progress"].as_f64().expect("a number"))
        .collect();
    assert!(done.len() >= 3, "{told:?}");
    assert!(done.windows(2).all(|two| two[0] < two[1]), "{done:?}");
    assert!(done[0] >= 1.0 && done[0] < 2.0, "{done:?}");
    assert!(done.last().is_some_and(|last| *last >= 2.0), "{done:?}");
    assert_eq!(told[0]["progressToken"], "film");
    assert_eq!(told[0]["total"], 3.0);
    assert_eq!(told[0]["message"], "drawing the pictures");
}

fn wait_for(what: &str, mut is_done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(start.elapsed() < Duration::from_secs(20), "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn is_running(pid: &str) -> bool {
    let out = Command::new("ps")
        .args(["-p", pid])
        .output()
        .expect("ps runs");
    out.status.success()
}

/// Starts a film that does not end. Returns the number of its call, and the process that draws it.
fn endless_film(client: &mut Client, folder: &Path) -> (u64, String) {
    let started = folder.join("started");
    let arguments = json!({"file": example("pouch"), "output_dir": folder.join("film")});
    let id = client.begin(
        "tools/call",
        &json!({"name": "film_design", "arguments": arguments}),
    );
    let mut pid = String::new();
    wait_for("the film starts", || {
        pid = std::fs::read_to_string(&started).unwrap_or_default();
        pid.ends_with('\n')
    });
    std::fs::remove_file(started).expect("it was there");
    (id, pid.trim().to_owned())
}

#[test]
fn blender_stops_with_the_call_and_with_the_client() {
    let folder = tempfile::tempdir().unwrap();
    let blender = endless_blender(folder.path());
    let (mut client, _) = Client::start(&["--blender", blender.to_str().unwrap()]);

    let (id, pid) = endless_film(&mut client, folder.path());
    let (page, _) = client.told("read_guide", &json!({"page": "making"}));
    assert!(!page.is_empty(), "the server answers during a film");
    let params = json!({"requestId": id, "reason": "enough"});
    client.send(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": params}));
    wait_for("a canceled film stops", || !is_running(&pid));

    let (_, pid) = endless_film(&mut client, folder.path());
    client.to = None;
    wait_for("the server ends", || {
        client.server.try_wait().unwrap().is_some()
    });
    assert!(!is_running(&pid), "Blender ends with the server");
}

/// A design with a mistake is checked, mended, and handed over, with the same server all the time. It has to
/// see each change to the file, and to a file that the design loads.
#[test]
fn an_agent_mends_a_design_and_hands_it_over() {
    let products = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/trials/products");
    let folder = tempfile::tempdir().unwrap();
    let right = std::fs::read_to_string(products.join("stuff_sack.star")).unwrap();
    let hem = "hem(body.top, depth = tunnel, folds = 2)\n";
    assert!(right.contains(hem), "the design has a hem to forget");
    let sack = folder.path().join("sack.star");
    std::fs::write(&sack, right.replace(hem, "")).unwrap();
    let to = folder.path().join("patterns");
    let (mut client, _) = Client::start(&[]);

    let (guide, _) = client.told("read_guide", &json!({}));
    assert!(guide.contains("check_design"), "it names the tools");
    let (said, is_error) = client.told("check_design", &json!({"file": sack}));
    assert!(
        !is_error && said.contains("error[unfinished-edge]"),
        "{said}"
    );
    assert!(
        said.contains("has no finish") && !said.contains("Sew:"),
        "{said}"
    );
    // The shape can be looked at in spite of the error, and is not written.
    let answer = client.call("render_design", &json!({"file": sack, "pixels": 400}));
    assert_eq!(answer["result"]["content"][1]["mimeType"], "image/png");
    let export = json!({"file": sack, "output_dir": to, "dxf": "parts"});
    let (said, is_error) = client.told("export_design", &export);
    assert!(is_error && said.contains("unfinished-edge"), "{said}");
    assert!(!to.exists(), "nothing is written");

    std::fs::write(&sack, right).unwrap();
    let (said, _) = client.told("check_design", &json!({"file": sack}));
    assert!(
        said.contains("every requirement met in 3 of 3 sizes"),
        "{said}"
    );
    assert!(said.contains("Pull drawstring through the hem"), "{said}");
    let (said, is_error) = client.told("export_design", &export);
    let files = said.lines().filter_map(|line| line.strip_prefix("wrote "));
    let files: Vec<&Path> = files.map(Path::new).collect();
    // The SVG, the PDF, the JSON, the list of parts, and a base and a body in each of three sizes.
    assert_eq!((is_error, files.len()), (false, 10), "{said}");
    assert!(files.iter().all(|file| file.is_file()), "{said}");

    // Two covers load their fabrics from one file, where the batting becomes narrower.
    let parts = folder.path().join("parts");
    std::fs::create_dir(&parts).unwrap();
    let shared = std::fs::read_to_string(products.join("parts/rail.star")).unwrap();
    std::fs::write(parts.join("rail.star"), &shared).unwrap();
    let covers = ["guard_rail_cover.star", "back_rail_cover.star"].map(|name| {
        let copy = folder.path().join(name);
        std::fs::copy(products.join(name), &copy).unwrap();
        copy
    });
    let shop = json!({"files": covers});
    let (before, _) = client.told("shop_for_designs", &shop);
    assert!(before.contains("fabric that is 228 cm wide"), "{before}");
    let narrower = shared.replace("usable_width = 2.28 * m", "usable_width = 1.14 * m");
    assert_ne!(narrower, shared);
    std::fs::write(parts.join("rail.star"), narrower).unwrap();
    let (after, _) = client.told("shop_for_designs", &shop);
    assert!(after.contains("fabric that is 114 cm wide"), "{after}");
}
