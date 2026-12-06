import { describe, expect, it } from "vitest";
import { BUILTIN_COMMANDS, COMMANDS, RUN_COMMAND as run, SLEEP_COMMAND as sleep } from "../test/slashFixtures";
import type { SlashCommand } from "./api";
import {
  choiceKey,
  commandPrefix,
  completeCommand,
  firstToken,
  habitCommand,
  habitHint,
  matchingCommands,
  reservedHint,
  retype,
  typeChoices,
} from "./slashLine";

const [event, block, todo] = BUILTIN_COMMANDS as [SlashCommand, SlashCommand, SlashCommand];

describe("firstToken", () => {
  it("is the first run of non-space characters", () => {
    expect(firstToken("  /sleep 11pm")).toEqual({ start: 2, end: 8, text: "/sleep" });
    expect(firstToken("   ")).toBeNull();
  });
});

describe("commandPrefix", () => {
  it("is the first token, without the slash, while the caret is at the end of it", () => {
    expect(commandPrefix("/", 1)).toBe("");
    expect(commandPrefix("/Sl", 3)).toBe("sl");
    expect(commandPrefix("/sleep 11pm", 6)).toBe("sleep");
    expect(commandPrefix("  /ru", 5)).toBe("ru");
    expect(commandPrefix("/run, 5k", 5)).toBe("run");
  });

  it("is null with the caret inside the token, before it, in the argument, or on a plain line", () => {
    // Inside a token that is already there: Enter must add, not rewrite it.
    expect(commandPrefix("/sleep 11pm", 3)).toBeNull();
    expect(commandPrefix("/sleep 11pm", 1)).toBeNull();
    expect(commandPrefix("/sleep 11pm", 7)).toBeNull();
    expect(commandPrefix("/sleep 11pm", 11)).toBeNull();
    expect(commandPrefix("/sleep", 0)).toBeNull();
    expect(commandPrefix("gym /sl", 7)).toBeNull();
    expect(commandPrefix("", 0)).toBeNull();
  });
});

describe("matchingCommands", () => {
  it("lists everything for an empty prefix, in order", () => {
    expect(matchingCommands(COMMANDS, "").map((c) => c.name)).toEqual(["event", "block", "todo", "sleep", "run"]);
  });

  it("matches the start of a name or an alias, not the middle", () => {
    expect(matchingCommands(COMMANDS, "s").map((c) => c.name)).toEqual(["sleep"]);
    expect(matchingCommands(COMMANDS, "ta").map((c) => c.name)).toEqual(["block"]);
    expect(matchingCommands(COMMANDS, "core-sleep/").map((c) => c.name)).toEqual(["sleep"]);
    expect(matchingCommands(COMMANDS, "leep")).toEqual([]);
  });

  it("puts a command named exactly by the prefix first, so Enter never completes to a longer name", () => {
    const runner: SlashCommand = { ...run, name: "runner", aliases: [], type_id: "running/runner", label: "Runner" };
    const commands = [runner, ...COMMANDS];
    expect(matchingCommands(commands, "run").map((c) => c.name)).toEqual(["run", "runner"]);
    // An alias counts as a name.
    const aliased = [runner, { ...run, name: "jog", aliases: ["run"] }];
    expect(matchingCommands(aliased, "run").map((c) => c.name)).toEqual(["jog", "runner"]);
    // Without an exact match the order of the list stays.
    expect(matchingCommands(commands, "ru").map((c) => c.name)).toEqual(["runner", "run"]);
  });
});

describe("completeCommand", () => {
  it("replaces the token with the name and one space, keeping the argument", () => {
    expect(completeCommand("/sl", sleep)).toEqual({ text: "/sleep ", caret: 7 });
    expect(completeCommand("/sl 11pm", sleep)).toEqual({ text: "/sleep 11pm", caret: 7 });
    expect(completeCommand("/", run)).toEqual({ text: "/run ", caret: 5 });
    expect(completeCommand("  /sl   11pm", sleep)).toEqual({ text: "/sleep 11pm", caret: 7 });
  });
});

describe("typeChoices", () => {
  it("is every command that makes a type, and /todo", () => {
    expect(typeChoices(COMMANDS).map(choiceKey)).toEqual(["core/event", "core/block", "todo", "core-sleep/night", "running/run"]);
    expect(typeChoices([{ ...run, type_id: null }])).toEqual([]);
  });
});

describe("retype", () => {
  it("replaces a command token and keeps the argument", () => {
    expect(retype("/sleep 11pm 7am", run, COMMANDS)).toEqual({ text: "/run 11pm 7am", caret: 13 });
    expect(retype("/slep 11pm", block, COMMANDS).text).toBe("/block 11pm");
  });

  it("puts the command in front of a plain line", () => {
    expect(retype("gym tue 6pm", run, COMMANDS).text).toBe("/run gym tue 6pm");
  });

  it("turns the first word into the command when it is the command's own name", () => {
    expect(retype("sleep 11pm 7am", sleep, COMMANDS).text).toBe("/sleep 11pm 7am");
    expect(retype("Sleep, 11pm", sleep, COMMANDS).text).toBe("/sleep 11pm");
    expect(retype("task essay", block, COMMANDS).text).toBe("/block essay");
    // Another type keeps every word.
    expect(retype("sleep 11pm", run, COMMANDS).text).toBe("/run sleep 11pm");
  });

  it("starts an empty line with the command", () => {
    expect(retype("", todo, COMMANDS)).toEqual({ text: "/todo ", caret: 6 });
  });

  it("removes the token for Event, and keeps /event where a slash title would turn into a command", () => {
    expect(retype("/sleep 11pm", event, COMMANDS).text).toBe("11pm");
    expect(retype("/sleep", event, COMMANDS).text).toBe("");
    expect(retype("gym", event, COMMANDS).text).toBe("gym");
    expect(retype("/sleep /run notes", event, COMMANDS).text).toBe("/event /run notes");
  });
});

describe("the habit hint", () => {
  it("names the command a plain line's first word is", () => {
    expect(habitCommand("sleep 11pm 7am", COMMANDS)).toBe(sleep);
    expect(habitHint("sleep 11pm 7am", COMMANDS)).toBe("/sleep makes it a Sleep");
    expect(habitHint("Task, essay", COMMANDS)).toBe("/block makes it a Task block");
    expect(habitHint("todo call mum", COMMANDS)).toBe("/todo adds it as a todo");
  });

  it("is not there for the event word, an id alias, a slash line, or other words", () => {
    expect(habitHint("event standup", COMMANDS)).toBeNull();
    expect(habitHint("core-sleep/night 11pm", COMMANDS)).toBeNull();
    expect(habitHint("/sleep 11pm", COMMANDS)).toBeNull();
    expect(habitHint("gym sleep", COMMANDS)).toBeNull();
    expect(habitHint("", COMMANDS)).toBeNull();
    expect(habitHint("sleep", [])).toBeNull();
  });
});

describe("the reserved-command hint", () => {
  it("points /go at the palette, in the platform's modifier, with a trailing comma and any case tolerated", () => {
    expect(reservedHint("/go fri", COMMANDS, "MacIntel")).toBe("⌘K goes to dates and places");
    expect(reservedHint("/Go, fri", COMMANDS, "MacIntel")).toBe("⌘K goes to dates and places");
    expect(reservedHint("  /go", COMMANDS, "MacIntel")).toBe("⌘K goes to dates and places");
    expect(reservedHint("/go fri", COMMANDS, "Linux x86_64")).toBe("Ctrl+K goes to dates and places");
  });

  it("points /help at the command list", () => {
    expect(reservedHint("/help", COMMANDS, "MacIntel")).toBe("Type / to list the commands");
    expect(reservedHint("/HELP, me", COMMANDS, "Linux x86_64")).toBe("Type / to list the commands");
  });

  it("is null for other names, plain words, a command later in the line, and a real command of that name", () => {
    expect(reservedHint("/gopher x", COMMANDS, "MacIntel")).toBeNull();
    expect(reservedHint("go fri", COMMANDS, "MacIntel")).toBeNull();
    expect(reservedHint("call /go", COMMANDS, "MacIntel")).toBeNull();
    expect(reservedHint("/sleep 11pm", COMMANDS, "MacIntel")).toBeNull();
    expect(reservedHint("", COMMANDS, "MacIntel")).toBeNull();
    const real: SlashCommand = { ...run, name: "go", aliases: [] };
    expect(reservedHint("/go fri", [...COMMANDS, real], "MacIntel")).toBeNull();
    const aliased: SlashCommand = { ...run, aliases: ["help"] };
    expect(reservedHint("/help", [...COMMANDS, aliased], "MacIntel")).toBeNull();
  });
});
