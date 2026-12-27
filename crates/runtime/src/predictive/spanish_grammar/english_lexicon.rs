pub(super) fn starts_with_english_vowel_sound(w: &str) -> bool {
    // Excepciones con sonido consonántico `/juː/` o `/w/` -> `a user`, `a URL`, `a unit`, `a one`
    if w.starts_with("user")
        || w.starts_with("unit")
        || w.starts_with("uniq")
        || w.starts_with("unif")
        || w.starts_with("util")
        || w.starts_with("univ")
        || w.starts_with("url")
        || w.starts_with("ui")
        || w.starts_with("use")
        || w == "one"
        || w.starts_with("once")
    {
        return false;
    }
    // Excepciones con `h` muda o siglas que suenan con vocal (`an hour`, `an LLM`, `an API`, `an HTML`, `an SQL`, `an MCP`, `an SDK`, `an IDE`)
    if matches!(
        w,
        "hour"
            | "hours"
            | "honest"
            | "honor"
            | "honour"
            | "html"
            | "http"
            | "https"
            | "sql"
            | "llm"
            | "mcp"
            | "sdk"
            | "ide"
            | "env"
            | "ssh"
            | "ssl"
            | "xml"
            | "npm"
            | "r15"
            | "ota"
    ) {
        return true;
    }
    matches!(w.as_bytes().first(), Some(b'a' | b'e' | b'i' | b'o' | b'u'))
}

pub(super) fn is_english_clear_plural(w: &str) -> bool {
    if w.len() < 4 || !w.ends_with('s') {
        return false;
    }
    // Excluir sustantivos/palabras singulares terminadas en `-s` (`process`, `status`, `this`, `class`, `focus`, `progress`, `windows`, `settings`, `analysis`)
    if w.ends_with("ss")
        || w.ends_with("us")
        || w.ends_with("is")
        || matches!(
            w,
            "this" | "yes" | "was" | "has" | "does" | "windows" | "macos" | "linux" | "always"
                | "less" | "plus" | "thus"
        )
    {
        return false;
    }
    matches!(
        w,
        "files"
            | "changes"
            | "errors"
            | "tests"
            | "updates"
            | "issues"
            | "warnings"
            | "branches"
            | "commits"
            | "components"
            | "dependencies"
            | "endpoints"
            | "features"
            | "functions"
            | "improvements"
            | "messages"
            | "modules"
            | "packages"
            | "permissions"
            | "platforms"
            | "preferences"
            | "processes"
            | "projects"
            | "regressions"
            | "resources"
            | "results"
            | "scripts"
            | "servers"
            | "sessions"
            | "suggestions"
            | "templates"
            | "threads"
            | "tokens"
            | "users"
            | "variables"
            | "bugs"
            | "logs"
            | "repos"
            | "skills"
    ) || w.ends_with("ies")
        || w.ends_with("tions")
        || w.ends_with("ments")
        || w.ends_with("ings")
}

pub(super) fn is_english_clear_singular(w: &str) -> bool {
    matches!(
        w,
        "file"
            | "change"
            | "error"
            | "test"
            | "update"
            | "issue"
            | "warning"
            | "branch"
            | "commit"
            | "component"
            | "dependency"
            | "endpoint"
            | "feature"
            | "function"
            | "improvement"
            | "message"
            | "module"
            | "package"
            | "permission"
            | "platform"
            | "preference"
            | "process"
            | "project"
            | "regression"
            | "resource"
            | "result"
            | "script"
            | "server"
            | "session"
            | "suggestion"
            | "template"
            | "thread"
            | "token"
            | "user"
            | "variable"
            | "bug"
            | "log"
            | "repo"
            | "skill"
            | "app"
            | "api"
            | "option"
            | "item"
            | "event"
            | "element"
            | "exception"
            | "example"
            | "extension"
            | "index"
            | "input"
            | "output"
            | "window"
            | "screen"
            | "panel"
            | "button"
            | "layout"
            | "build"
            | "diff"
            | "patch"
            | "prompt"
            | "workspace"
            | "problem"
            | "solution"
            | "system"
            | "version"
            | "release"
    )
}

pub(super) fn is_known_english_noun_or_adj(w: &str) -> bool {
    is_english_clear_singular(w)
        || matches!(
            w,
            "async"
                | "auto"
                | "automatic"
                | "empty"
                | "exact"
                | "extra"
                | "internal"
                | "invalid"
                | "open"
                | "old"
                | "other"
                | "unified"
                | "unique"
                | "unit"
                | "url"
                | "ui"
                | "new"
                | "clean"
                | "fast"
                | "full"
                | "good"
                | "quick"
                | "real"
                | "short"
                | "simple"
                | "small"
                | "local"
                | "global"
                | "hour"
                | "honest"
                | "html"
                | "sql"
                | "llm"
                | "mcp"
                | "sdk"
                | "ide"
                | "env"
        )
}

pub(super) fn is_english_base_verb(w: &str) -> bool {
    matches!(
        w,
        "add"
            | "apply"
            | "audit"
            | "avoid"
            | "break"
            | "build"
            | "check"
            | "clean"
            | "commit"
            | "compile"
            | "continue"
            | "create"
            | "debug"
            | "delete"
            | "deploy"
            | "explain"
            | "fail"
            | "find"
            | "fix"
            | "get"
            | "handle"
            | "help"
            | "implement"
            | "improve"
            | "install"
            | "keep"
            | "list"
            | "load"
            | "make"
            | "merge"
            | "open"
            | "optimize"
            | "parse"
            | "patch"
            | "print"
            | "publish"
            | "pull"
            | "push"
            | "read"
            | "refactor"
            | "remove"
            | "render"
            | "reset"
            | "restart"
            | "revert"
            | "review"
            | "run"
            | "save"
            | "search"
            | "send"
            | "set"
            | "show"
            | "skip"
            | "start"
            | "stop"
            | "summarize"
            | "support"
            | "sync"
            | "test"
            | "update"
            | "upgrade"
            | "upload"
            | "use"
            | "validate"
            | "verify"
            | "work"
            | "write"
    )
}

pub(super) fn is_english_third_person_verb(w: &str) -> bool {
    matches!(
        w,
        "adds"
            | "applies"
            | "breaks"
            | "builds"
            | "checks"
            | "compiles"
            | "continues"
            | "creates"
            | "deletes"
            | "explains"
            | "fails"
            | "finds"
            | "fixes"
            | "gets"
            | "handles"
            | "helps"
            | "implements"
            | "improves"
            | "keeps"
            | "loads"
            | "makes"
            | "merges"
            | "opens"
            | "optimizes"
            | "parses"
            | "pushes"
            | "reads"
            | "refactors"
            | "removes"
            | "renders"
            | "restarts"
            | "reviews"
            | "runs"
            | "saves"
            | "searches"
            | "sends"
            | "shows"
            | "starts"
            | "stops"
            | "supports"
            | "updates"
            | "uses"
            | "verifies"
            | "works"
            | "writes"
    )
}
