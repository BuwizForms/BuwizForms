// Real-window screenshots of the mark on a taxpayer that another account shares with this one: Home's two groups, the tax profile and
// a return, with the title bar. `just nsh-shots shared` saves them. Headless (plain nsh test) it takes no pictures and passes.
import { open, test } from "nsh/test";
import { LOOKS, shoot } from "./shoot";

for (const look of LOOKS) {
  test(`shared with you, ${look.name}`, async () => {
    const app = await open("../HomeDemo.tsx", {
      width: look.width, height: look.height, platform: look.platform, colorScheme: look.colorScheme,
      host: { params: { second: true, shared: "file" } },
    });
    await app.waitFor("id:home-shared", { timeout: 30_000 });
    await app.scroll("id:main-scroll", 5000);
    await app.wait(800);
    await shoot(app, `shared-${look.name}-home`);
    await app.press("id:home-tp-000111225");
    await app.waitFor("id:shared-line", { timeout: 30_000 });
    await app.wait(800);
    await shoot(app, `shared-${look.name}-profile`);
    await app.press(look.width > 600 ? "id:tb-back" : "id:tab-home");
    await app.waitFor("id:home-tp-000111225-next", { timeout: 30_000 });
    await app.press("id:home-tp-000111225-next");
    await app.waitFor("id:form-page", { timeout: 30_000 });
    await app.wait(1500);
    await shoot(app, `shared-${look.name}-form`);
  }, 120_000);
}
