// Match crates/runtime/build.rs so local QA exercises the embedded client.
import { readFileSync } from "node:fs";

export function readWebClient() {
  const base = new URL("../crates/runtime/src/", import.meta.url);
  const read = name => readFileSync(new URL(name, base), "utf8");
  return read("web_client.html").replace(/^\/\* @inline ([\w.-]+) \*\/$/gm,
    (_, name) => read("web_client/" + name).replace(/[\r\n]+$/, ""));
}
