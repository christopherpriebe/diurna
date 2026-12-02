import { describe, expect, it } from "vitest";
import { makeNode, makeTodo } from "../test/todoFixtures";
import { NO_ESTIMATE_NOTE, TOO_LONG_CHIP, isTooLongLeaf, todoFacts, unplacedNote } from "./todoChips";

const TODAY = "2026-10-14";
const leaf = (estimate: number | null) => makeNode(makeTodo("t", { estimate_min: estimate }));

describe("todoFacts: the fill note", () => {
  it("shows the note it is given on a leaf that is not too long", () => {
    expect(todoFacts(leaf(60), [], TODAY, null, 90, unplacedNote("too_big")).fill).toEqual(unplacedNote("too_big"));
    expect(todoFacts(leaf(null), [], TODAY, null, 90, NO_ESTIMATE_NOTE).fill).toBe(NO_ESTIMATE_NOTE);
  });

  it("drops 'bigger than every block' on a todo that is too long: one warning per row", () => {
    const facts = todoFacts(leaf(300), [], TODAY, null, 90, unplacedNote("too_big"));
    expect(facts.tooLong).toBe(TOO_LONG_CHIP);
    expect(facts.fill).toBeNull();
  });

  it("keeps the other reasons next to the Too long warning", () => {
    const facts = todoFacts(leaf(300), [], TODAY, null, 90, unplacedNote("no_space"));
    expect(facts.tooLong).toBe(TOO_LONG_CHIP);
    expect(facts.fill).toEqual(unplacedNote("no_space"));
  });

  it("keeps 'bigger than every block' when the threshold is off", () => {
    expect(todoFacts(leaf(300), [], TODAY, null, null, unplacedNote("too_big")).fill).toEqual(unplacedNote("too_big"));
  });
});

describe("isTooLongLeaf", () => {
  it("is an open leaf whose estimate is over the threshold", () => {
    expect(isTooLongLeaf(leaf(91), 90)).toBe(true);
    expect(isTooLongLeaf(leaf(90), 90)).toBe(false);
    expect(isTooLongLeaf(leaf(75), 90)).toBe(false);
  });

  it("is never true without an estimate or with the threshold off", () => {
    expect(isTooLongLeaf(leaf(null), 90)).toBe(false);
    expect(isTooLongLeaf(leaf(300), null)).toBe(false);
  });

  it("is never true for a done todo or one with open parts", () => {
    expect(isTooLongLeaf(makeNode(makeTodo("t", { estimate_min: 300, done: true })), 90)).toBe(false);
    const parent = makeNode(makeTodo("p", { estimate_min: 300 }), { children: [makeNode(makeTodo("c", { parent_id: "p" }))] });
    expect(isTooLongLeaf(parent, 90)).toBe(false);
  });
});
