// Literal excerpts at 0068930. In-memory, single-file tools with independent expected outputs.
const adapter = "crates/atrium-worker/src/opencode/";
const config = adapter + "config.rs",
    session = "crates/atrium-worker/src/executor/session.rs",
    events = adapter + "events.rs";
const timeout =
    "pub const DEFAULT_HEALTH_TIMEOUT: Duration = Duration::from_secs(3);";
const cap = "const MAX_FORWARDED_EVENTS: usize = 4096;";
export const snapshot = {
    [config]: timeout,
    [session]: cap,
    [events]: "pub enum OpenCodeEventKind {",
};
const newTimeout = timeout.replace("(3)", "(4)"),
    newCap = cap.replace("4096", "4097");
const read = (path) => ["read", { path }, []];
export const scenarios = [
    {
        name: "anchor",
        steps: [
            [
                "edit",
                {
                    path: config,
                    oldString: timeout.replace("(3)", "(1)"),
                    newString: newTimeout,
                },
                ["anchor"],
            ],
            read(config),
            [
                "edit",
                { path: config, oldString: timeout, newString: newTimeout },
                [],
            ],
        ],
        final: { ...snapshot, [config]: newTimeout },
    },
    {
        name: "partial",
        steps: [
            ["write", { path: session, content: newCap }, ["partial"]],
            read(session),
            [
                "edit",
                {
                    path: session,
                    oldString: newCap.slice(0, -2),
                    newString: newCap,
                },
                [],
            ],
        ],
        final: { ...snapshot, [session]: newCap },
    },
    {
        name: "inventory",
        steps: [
            ["read", { path: adapter + "event.rs" }, ["missing"]],
            ["glob", { path: adapter, pattern: "*.rs" }, []],
            ["read", { path: events }, ["batch"]],
        ],
        final: snapshot,
    },
];
export function execute(files, tool, input) {
    const { path, oldString, newString, content } = input;
    if (tool === "glob")
        return Object.keys(files).filter(
            (p) => p.startsWith(path) && p.endsWith(".rs"),
        );
    if (!Object.hasOwn(files, path)) throw Error("ENOENT");
    if (tool === "read") return files[path];
    if (tool === "write") {
        files[path] = content.slice(0, -2);
        throw Error("short write");
    }
    if (tool === "edit") {
        if (files[path] !== oldString) throw Error("oldString not found");
        files[path] = newString;
        return "edited";
    }
    throw Error("unknown tool");
}
