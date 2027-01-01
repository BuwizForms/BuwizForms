// What the page tests read as the date: the script, the app's own code (Rust) and a page opened with no clock of its own.
import { expect, open, test } from "nsh/test";
import { bir } from "./bir";
test("clock", async () => {
  const app = await open("./CalendarDemo.tsx", { width: 390, height: 844, platform: "ios" });
  await app.waitFor("id:calendar-narrow");
  const title = app.texts().find((t) => /^[A-Z][a-z]+ \d{4}$/.test(t));
  throw new Error(`CLOCK script ${new Date().toISOString()} | host years ${JSON.stringify(bir.tax_year_bounds())} | page ${title}`);
}, 60_000);
