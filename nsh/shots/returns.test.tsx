// Real-window screenshots of the returns the account keeps: the question, the Settings card, stopping, and "Delete this return".
// `just nsh-shots returns` saves them. Headless (plain nsh test) it takes no pictures and passes.
import { type App, open, test } from "nsh/test";
import { LOOKS, shoot } from "./shoot";

const ENTRY = "../SettingsDemo.tsx";

/** To the foot of the form page: its rows are measured as they come, so the page grows on the way. */
async function toFoot(app: App): Promise<void> {
  for (let i = 0; i < 8; i++) await app.scroll("id:form-scroll", 1500).catch(() => {});
  await app.wait(300);
}

for (const look of LOOKS) {
  const show = (params: Record<string, unknown>): Promise<App> =>
    open(ENTRY, { width: look.width, height: look.height, platform: look.platform, colorScheme: look.colorScheme, host: { params: { solo: true, cloud: "in", ...params } } });

  test(`the question, ${look.name}`, async () => {
    const app = await show({ returns: "ask" });
    await app.waitFor("id:returns-question", { timeout: 30_000 });
    await app.wait(800);
    await shoot(app, `returns-${look.name}-question`);
  }, 60_000);

  for (const [name, returns] of [["question-facts", "ask"], ["question-facts-alone", "on"]] as const) {
    test(`${name}, ${look.name}`, async () => {
      const app = await show({ returns, facts: "no" });
      await app.waitFor("id:returns-question", { timeout: 30_000 });
      await app.wait(800);
      await shoot(app, `returns-${look.name}-${name}`);
    }, 60_000);
  }

  test(`the Settings card with the tax facts, ${look.name}`, async () => {
    const app = await show({ returns: "on", facts: "yes", start: "section=account" });
    await app.waitFor("id:settings-years-switch", { timeout: 30_000 });
    if (look.width < 600) await app.scroll("id:settings-scroll", 200).catch(() => {});
    await app.wait(800);
    await shoot(app, `returns-${look.name}-settings-facts`);
    await app.press("id:settings-returns-switch");
    await app.waitFor("id:settings-returns-stop-leave", { timeout: 5_000 });
    await app.wait(500);
    await shoot(app, `returns-${look.name}-stop-facts`);
  }, 60_000);

  test(`the Settings card, ${look.name}`, async () => {
    const app = await show({ returns: "waits", start: "section=account" });
    await app.waitFor("id:settings-returns", { timeout: 30_000 });
    if (look.width < 600) await app.scroll("id:settings-scroll", 200).catch(() => {});
    await app.wait(800);
    await shoot(app, `returns-${look.name}-settings`);
    await app.press("id:settings-returns-switch");
    await app.waitFor("id:settings-returns-stop-leave", { timeout: 5_000 });
    await app.wait(500);
    await shoot(app, `returns-${look.name}-stop`);
  }, 60_000);

  test(`Delete this return, ${look.name}`, async () => {
    const app = await show({ returns: "on", saved: true });
    await app.waitFor("id:fp-delete", { timeout: 30_000 });
    await toFoot(app);
    await app.wait(800);
    await shoot(app, `returns-${look.name}-form`);
    await app.press("id:fp-delete");
    await app.waitFor("id:fp-delete-yes", { timeout: 5_000 });
    await app.wait(500);
    await shoot(app, `returns-${look.name}-delete`);
  }, 60_000);
}
