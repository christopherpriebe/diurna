import { describe, expect, it } from "vitest";
import { createDemoApi } from "./demoApi";
import { namesTime, typedLength } from "./quickLine";

/** The first reading of `line` on Wed 14 Oct 2026, from a fresh demo. */
async function read(line: string) {
  const [reading] = await createDemoApi().parseReadings(line, "2026-10-14");
  if (!reading) throw new Error(`no reading for ${line}`);
  return reading;
}

describe("the demo parser's lengths", () => {
  it("reads compound and decimal forms like the core", () => {
    expect(typedLength("45m")).toBe(45);
    expect(typedLength("90min")).toBe(90);
    expect(typedLength("2h")).toBe(120);
    expect(typedLength("2hrs")).toBe(120);
    expect(typedLength("2hours")).toBe(120);
    expect(typedLength("1h30m")).toBe(90);
    expect(typedLength("1.5h")).toBe(90);
    expect(typedLength("1h45min")).toBe(105);
  });

  it("takes the last length token, and zero or none is no length", () => {
    expect(typedLength("45m then 2h")).toBe(120);
    expect(typedLength("1h 30m")).toBe(30);
    expect(typedLength("2h 0m")).toBeNull();
    expect(typedLength("11pm 7am")).toBeNull();
    expect(typedLength("1h30")).toBeNull();
    expect(typedLength("5k run")).toBeNull();
    expect(typedLength("10 mon")).toBeNull();
    // The core reads one token at a time: a unit after a space is a word.
    expect(typedLength("90 min")).toBeNull();
  });

  it("sets the duration of a reading from the last token and keeps the other words", async () => {
    expect(await read("/run 1h30m")).toMatchObject({ title: "Run", dur_min: 90 });
    expect(await read("/run 45m easy 1.5h")).toMatchObject({ title: "Easy", dur_min: 90 });
  });
});

describe("the demo parser's times", () => {
  it("names 12-hour, single-letter and 24-hour times and ranges", () => {
    for (const text of ["7am", "2:30pm", "9:15a", "9p", "23:30", "09:00", "9-11am", "10:00-17:30", "gym at 6pm"]) {
      expect(namesTime(text), text).toBe(true);
    }
  });

  it("does not take bare numbers, dates, lengths or invalid times for a time", () => {
    for (const text of ["", "9", "week 12", "2026-10-14", "10/14", "5k", "45m", "25:00", "9:75", "13pm", "9 a meeting", "9apple"]) {
      expect(namesTime(text), text).toBe(false);
    }
  });

  it("reads 24-hour and single-letter times in a reading", async () => {
    expect(await read("/sleep 23:30 7:15a")).toMatchObject({ start_min: 23 * 60 + 30, dur_min: 465 });
    expect(await read("/block Work 9:15a 2h")).toMatchObject({ title: "Work", start_min: 555, dur_min: 120 });
    expect(await read("/run 17:30-18:15")).toMatchObject({ start_min: 17 * 60 + 30, dur_min: 45 });
  });

  it("leaves a number that is no time in the title", async () => {
    expect(await read("room 25:00")).toMatchObject({ title: "Room 25:00", start_min: 900 }); // today at 14:20: the next full hour
  });

  it("lets a bare range start take the end's marker without landing after it", async () => {
    expect(await read("/block 11-2pm")).toMatchObject({ start_min: 11 * 60, dur_min: 180 });
    expect(await read("/block 9-11am")).toMatchObject({ start_min: 9 * 60, dur_min: 120 });
  });
});

describe("the demo's plugin readings", () => {
  it("keep the core's +preset on /sleep and on a GD session", async () => {
    const api = createDemoApi();
    const [night] = await api.parseReadings("/sleep +gym", "2026-10-14");
    expect(night).toMatchObject({ plugin: "core-sleep", preset: "gym" });
    await api.reEnablePlugin("demo-geometry");
    const [session] = await api.parseReadings("/gd Bloodbath +gym", "2026-10-14");
    expect(session).toMatchObject({ plugin: "demo-geometry", preset: "gym" });
  });
});
