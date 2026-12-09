import type { Extension } from "@codemirror/state";
import { StreamLanguage } from "@codemirror/language";

/** CodeMirror language for a file name (loaded lazily). */
export async function languageFor(name: string): Promise<Extension | null> {
  const lower = name.toLowerCase();
  const ext = lower.includes(".") ? lower.slice(lower.lastIndexOf(".") + 1) : lower;
  switch (ext) {
    case "js": case "mjs": case "cjs": return (await import("@codemirror/lang-javascript")).javascript();
    case "jsx": return (await import("@codemirror/lang-javascript")).javascript({ jsx: true });
    case "ts": case "mts": case "cts": return (await import("@codemirror/lang-javascript")).javascript({ typescript: true });
    case "tsx": return (await import("@codemirror/lang-javascript")).javascript({ jsx: true, typescript: true });
    case "json": case "jsonc": return (await import("@codemirror/lang-json")).json();
    case "md": case "markdown": case "mdx": return (await import("@codemirror/lang-markdown")).markdown();
    case "rs": return (await import("@codemirror/lang-rust")).rust();
    case "py": return (await import("@codemirror/lang-python")).python();
    case "go": return (await import("@codemirror/lang-go")).go();
    case "java": return (await import("@codemirror/lang-java")).java();
    case "html": case "htm": case "vue": case "svelte": return (await import("@codemirror/lang-html")).html();
    case "css": case "scss": case "less": return (await import("@codemirror/lang-css")).css();
    case "xml": case "svg": case "plist": return (await import("@codemirror/lang-xml")).xml();
    case "yml": case "yaml": return (await import("@codemirror/lang-yaml")).yaml();
    case "sql": return (await import("@codemirror/lang-sql")).sql();
    case "php": return (await import("@codemirror/lang-php")).php();
    case "c": case "h": case "cc": case "cpp": case "hpp": case "m": case "mm": return (await import("@codemirror/lang-cpp")).cpp();
    case "kt": case "kts": return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/clike")).kotlin);
    case "scala": return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/clike")).scala);
    case "cs": return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/clike")).csharp);
    case "swift": return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/swift")).swift);
    case "rb": return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/ruby")).ruby);
    case "sh": case "bash": case "zsh": case "env": return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/shell")).shell);
    case "toml": return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/toml")).toml);
    case "groovy": case "gradle": return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/groovy")).groovy);
    case "lua": return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/lua")).lua);
    case "dockerfile": return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/dockerfile")).dockerFile);
    case "properties": case "ini": case "cfg": case "conf": return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/properties")).properties);
    case "proto": return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/protobuf")).protobuf);
    case "diff": case "patch": return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/diff")).diff);
    default:
      if (lower === "makefile") return null;
      if (lower.startsWith("dockerfile")) return StreamLanguage.define((await import("@codemirror/legacy-modes/mode/dockerfile")).dockerFile);
      return null;
  }
}
