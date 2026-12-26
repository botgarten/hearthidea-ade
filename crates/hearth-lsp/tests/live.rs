//! Installs real language servers into a temporary support folder and asks them for completions.
//! Needs the network (and npm): `cargo test -p hearth-lsp --test live -- --ignored --nocapture`.

use hearth_lsp::{Lsp, ServerId, servers};
use std::sync::OnceLock;
use std::time::Duration;

/// One support folder for the whole test binary (tests run in parallel; the env var is global).
fn use_temp_support() {
    static SUPPORT: OnceLock<tempfile::TempDir> = OnceLock::new();
    let dir = SUPPORT.get_or_init(|| tempfile::tempdir().unwrap());
    unsafe { std::env::set_var("HEARTH_SUPPORT_DIR", dir.path()) };
}

fn labels(c: &hearth_lsp::Completions) -> Vec<String> {
    c.items
        .iter()
        .filter_map(|i| i["label"].as_str().map(str::to_string))
        .collect()
}

#[allow(clippy::too_many_arguments)]
async fn complete_eventually(
    lsp: &Lsp,
    root: &str,
    path: &str,
    text: &str,
    line: u32,
    ch: u32,
    trigger: Option<&str>,
    want: &str,
) -> Vec<String> {
    // Servers index the project first; ask again until the item shows up.
    let mut last = vec![];
    for version in 1..=30 {
        match lsp
            .complete(
                root,
                path,
                version,
                text.to_string(),
                line,
                ch,
                trigger.map(str::to_string),
            )
            .await
        {
            Ok(c) => {
                last = labels(&c);
                if last.iter().any(|l| l.starts_with(want)) {
                    return last;
                }
            }
            Err(e) => eprintln!("{path}: {e}"),
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    last
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn real_servers_complete() {
    use_temp_support();
    // No dot in the folder name: schema globs (`**/.github/…`) skip hidden parents.
    let project = tempfile::Builder::new().prefix("hearth-lsp").tempdir().unwrap();
    let root = project
        .path()
        .canonicalize()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let lsp = Lsp::new(|e| eprintln!("event: {:?} {} {:?}", e.server, e.state, e.message));

    for id in [ServerId::Typescript, ServerId::Yaml, ServerId::Rust] {
        let t = std::time::Instant::now();
        servers::install(id).unwrap_or_else(|e| panic!("install {id:?}: {e}"));
        eprintln!("installed {id:?} in {:?}: {:?}", t.elapsed(), servers::status(id));
    }

    // TypeScript: members of a string.
    let ts = format!("{root}/index.ts");
    let text = "const s = 'abc';\ns.";
    std::fs::write(&ts, text).unwrap();
    let l = complete_eventually(&lsp, &root, &ts, text, 1, 2, Some("."), "toUpperCase").await;
    assert!(l.iter().any(|x| x == "toUpperCase"), "typescript: {l:?}");

    // Rust: methods of a String in a cargo project.
    std::fs::create_dir_all(format!("{root}/src")).unwrap();
    std::fs::write(
        format!("{root}/Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    let rs = format!("{root}/src/main.rs");
    let text = "fn main() {\n    let s = String::new();\n    s.\n}\n";
    std::fs::write(&rs, text).unwrap();
    let l = complete_eventually(&lsp, &root, &rs, text, 2, 6, Some("."), "push_str").await;
    assert!(
        l.iter().any(|x| x.starts_with("push_str")),
        "rust: {:?}",
        &l[..l.len().min(20)]
    );

    // YAML: a GitHub workflow gets its schema from the SchemaStore catalog.
    std::fs::create_dir_all(format!("{root}/.github/workflows")).unwrap();
    let yml = format!("{root}/.github/workflows/ci.yml");
    let text = "name: ci\non:\n  pu\n";
    std::fs::write(&yml, text).unwrap();
    let l = complete_eventually(&lsp, &root, &yml, text, 2, 4, None, "push").await;
    assert!(
        l.iter().any(|x| x == "push" || x == "pull_request"),
        "yaml: {l:?}"
    );

    lsp.kill_all();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn jdtls_completes_java() {
    use_temp_support();
    // No dot in the folder name: schema globs (`**/.github/…`) skip hidden parents.
    let project = tempfile::Builder::new().prefix("hearth-lsp").tempdir().unwrap();
    let root = project
        .path()
        .canonicalize()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let lsp = Lsp::new(|e| eprintln!("event: {:?} {} {:?}", e.server, e.state, e.message));
    let t = std::time::Instant::now();
    servers::install(ServerId::Java).expect("install jdtls");
    eprintln!(
        "installed jdtls in {:?}: {:?}",
        t.elapsed(),
        servers::status(ServerId::Java)
    );

    std::fs::create_dir_all(format!("{root}/src/demo")).unwrap();
    let java = format!("{root}/src/demo/Main.java");
    let text = "package demo;\n\npublic class Main {\n    public static void main(String[] args) {\n        String s = \"x\";\n        s.\n    }\n}\n";
    std::fs::write(&java, text).unwrap();
    let l = complete_eventually(&lsp, &root, &java, text, 5, 10, Some("."), "toUpperCase").await;
    assert!(
        l.iter().any(|x| x.starts_with("toUpperCase")),
        "java: {:?}",
        &l[..l.len().min(20)]
    );
    let typed = text.replace("s.\n", "s.toU\n");
    let c = lsp.complete(&root, &java, 50, typed, 5, 13, None).await.unwrap();
    assert!(
        labels(&c).iter().any(|x| x.starts_with("toUpperCase")),
        "java prefix: {:?}",
        labels(&c)
    );
    // jdtls sends snippets and resolves documentation lazily.
    let c = lsp
        .complete(&root, &java, 100, text.into(), 5, 10, Some(".".into()))
        .await
        .unwrap();
    let item = c
        .items
        .iter()
        .find(|i| i["label"].as_str().is_some_and(|l| l.starts_with("substring")))
        .unwrap()
        .clone();
    eprintln!("item: {item}");
    let r = lsp.resolve(&root, &java, item).await.unwrap();
    eprintln!(
        "resolved: {}",
        r.to_string().chars().take(600).collect::<String>()
    );
    lsp.kill_all();
}

/// Spring Tools with jdtls on a small Spring Boot project, using the servers installed in the
/// real support folder: `cargo test -p hearth-lsp --test live spring -- --ignored --nocapture`.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn spring_tools_indexes_beans_and_completes_properties() {
    if servers::status(ServerId::Spring).path.is_none() || servers::status(ServerId::Java).path.is_none() {
        eprintln!("Spring Tools or jdtls isn't installed – skipped");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().to_string_lossy().into_owned();
    let w = |p: &str, s: &str| {
        let f = dir.path().join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, s).unwrap();
    };
    w("pom.xml", r#"<project xmlns="http://maven.apache.org/POM/4.0.0"><modelVersion>4.0.0</modelVersion>
<parent><groupId>org.springframework.boot</groupId><artifactId>spring-boot-starter-parent</artifactId><version>3.4.0</version></parent>
<groupId>demo</groupId><artifactId>demo</artifactId><version>1</version>
<dependencies><dependency><groupId>org.springframework.boot</groupId><artifactId>spring-boot-starter-web</artifactId></dependency></dependencies></project>"#);
    w("src/main/java/demo/App.java", "package demo;\n@org.springframework.boot.autoconfigure.SpringBootApplication\npublic class App {}\n");
    w("src/main/java/demo/Greeter.java", "package demo;\n@org.springframework.stereotype.Service\npublic class Greeter {}\n");
    w("src/main/java/demo/Hello.java", "package demo;\nimport org.springframework.web.bind.annotation.*;\n@RestController\npublic class Hello {\n  private final Greeter greeter;\n  public Hello(Greeter greeter) { this.greeter = greeter; }\n  @GetMapping(\"/hello\")\n  public String hello() { return \"hi\"; }\n}\n");
    w("src/main/resources/application.properties", "server.p\n");

    let lsp = Lsp::new(|e| eprintln!("lsp: {:?} {} {:?}", e.server, e.state, e.message));
    let mut beans = serde_json::Value::Null;
    for i in 0..90 {
        match lsp.spring_index(&root).await {
            Ok(projects) => {
                eprintln!("[{i}] projects: {:?}", projects.iter().map(|p| (&p.name, p.indexed, p.beans.as_array().map(Vec::len))).collect::<Vec<_>>());
                if let Some(p) = projects.iter().find(|p| p.beans.as_array().is_some_and(|b| b.len() >= 3)) {
                    beans = p.beans.clone();
                    break;
                }
            }
            Err(e) => eprintln!("[{i}] {e}"),
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    let names: Vec<&str> = beans.as_array().map(|a| a.iter().filter_map(|b| b["name"].as_str()).collect()).unwrap_or_default();
    eprintln!("beans: {names:?}");
    assert!(names.contains(&"greeter") && names.contains(&"hello"), "beans: {names:?}");
    let hello = beans.as_array().unwrap().iter().find(|b| b["name"] == "hello").unwrap();
    eprintln!("hello: {}", serde_json::to_string(hello).unwrap().chars().take(1500).collect::<String>());
    assert_eq!(hello["injectionPoints"][0]["type"], "demo.Greeter");

    let props = format!("{root}/src/main/resources/application.properties");
    let got = complete_eventually(&lsp, &root, &props, "server.p\n", 0, 8, None, "server.port").await;
    eprintln!("completions: {:?}", got.iter().take(8).collect::<Vec<_>>());
    assert!(got.iter().any(|l| l.starts_with("server.port")));
    // jdtls keeps its Eclipse metadata out of the project (no unversioned files for Git).
    for f in [".project", ".classpath", ".settings", ".factorypath"] {
        assert!(!std::path::Path::new(&format!("{root}/{f}")).exists(), "{f} written into the project");
    }
    lsp.kill_all();
}

/// Definition, hover, rename and formatting from the TypeScript server (small download).
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn typescript_answers_queries() {
    use hearth_lsp::Query;
    use_temp_support();
    let project = tempfile::Builder::new().prefix("hearth-lsp").tempdir().unwrap();
    let root = project.path().canonicalize().unwrap().to_string_lossy().into_owned();
    let lsp = Lsp::new(|e| eprintln!("event: {:?} {} {:?}", e.server, e.state, e.message));
    servers::install(ServerId::Typescript).unwrap();
    std::fs::write(format!("{root}/tsconfig.json"), "{\"compilerOptions\": {\"module\": \"esnext\"}}").unwrap();
    std::fs::write(format!("{root}/lib.ts"), "/** Adds. */\nexport function add(a: number, b: number) { return a + b }\n").unwrap();
    let main = format!("{root}/main.ts");
    let text = "import { add } from './lib';\nconsole.log(add(1,2))\n";
    std::fs::write(&main, text).unwrap();
    let ask = |v: i64, q: Query| lsp.query(&root, &main, v, text.to_string(), q);
    let mut def = serde_json::Value::Null;
    for v in 1..=20 {
        def = ask(v, Query::Definition { line: 1, character: 13 }).await.unwrap_or_default();
        if def.to_string().contains("lib.ts") {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    eprintln!("definition {def}");
    assert!(def.to_string().contains("lib.ts"));
    let hover = ask(30, Query::Hover { line: 1, character: 13 }).await.unwrap();
    eprintln!("hover {hover}");
    assert!(hover.to_string().contains("Adds."));
    let rename = ask(31, Query::Rename { line: 1, character: 13, new_name: "plus".into() }).await.unwrap();
    eprintln!("rename {rename}");
    assert!(rename.to_string().contains("lib.ts") && rename.to_string().contains("main.ts"));
    let format = ask(32, Query::Format { tab_size: 2 }).await.unwrap();
    eprintln!("format {format}");
    assert!(format.as_array().is_some_and(|a| !a.is_empty()));
    lsp.kill_all();
}
