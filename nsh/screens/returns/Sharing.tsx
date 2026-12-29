// The sharing page of one TIN: for each account it is shared with, what that account may view of the returns kept online. Inviting,
// ending a share and what it may file stay on My TINs, on the account's website.
import { effect, signal, untracked, View } from "nsh";
import type { ReturnsView, TinShare } from "../../bir";
import { shortDate } from "../../lib/dates";
import { formatTin } from "../../lib/format";
import { app, go, store } from "../../shell";
import { AppButton, Card, CheckRow, Code, ListGroup, MetaLine, NameCell, PageHeader, RadioGroup, Sheet, Text } from "../../ui";
import { openAction } from "../taxpayer/TinChip";
import { formGroups, NOT_KEPT_LINE, roleLine, SHARING_LINE, toggled, VIEWS } from "./sharingWords";
import { loadShares, saveView, sharesError, sharesOf, sharesSaving, sharingRow } from "./sharingState";

export function Sharing() {
  const id = () => sharingRow()?.profile_id ?? null;
  effect(() => {
    const row = id();
    if (row) untracked(() => void loadShares(row));
  });
  const kept = () => (id() ? sharesOf(id() as string) : null);
  const failed = () => (id() ? sharesError(id() as string) : "");
  const on = () => store.returnsOnline().on;
  const website = () => app.branch()?.copy_my_tins_url ?? null;
  /** The share whose forms are being chosen, and the codes ticked so far. */
  const choosing = signal<TinShare | null>(null);
  const ticked = signal<string[]>([]);
  const choose = (share: TinShare) => {
    ticked.set([...share.forms]);
    choosing.set(share);
  };
  const pick = (share: TinShare, view: ReturnsView) => {
    if (view === "forms") choose(share);
    else if (view !== share.view) void saveView(id() as string, share, view, []);
  };
  const saveForms = () => {
    const share = choosing();
    choosing.set(null);
    if (share && id()) void saveView(id() as string, share, "forms", ticked());
  };
  const groups = () => formGroups(kept()?.forms ?? [], app.yearForms());
  const title = (code: string) => store.screenIndex().find((f) => f.c === code)?.t ?? "";
  return (
    <View testID="sharing" class="w-full gap-4">
      <PageHeader title="Sharing" meta={<MetaLine parts={[app.branch()?.name ?? "", formatTin(app.branch()?.tin ?? "")]} />} lede={SHARING_LINE} />
      <If when={!id()}>
        <Text testID="sharing-not-yours" tone="fg2">You can share this TIN once it is verified on your account.</Text>
      </If>
      <If when={id() && !on()}>
        <Card testID="sharing-not-kept" class="gap-3 py-4">
          <Text>{NOT_KEPT_LINE}</Text>
          <View class="flex-row">
            <AppButton testID="sharing-settings" label="Open Settings" onPress={() => go("settings", { section: "account" })} />
          </View>
        </Card>
      </If>
      <If when={failed()}>
        <View class="w-full flex-row flex-wrap items-center gap-3">
          <Text testID="sharing-failed" tone="danger" class="min-w-0 flex-1">{failed()}</Text>
          <AppButton testID="sharing-retry" size="sm" label="Try again" onPress={() => void loadShares(id() as string)} />
        </View>
      </If>
      <If when={id() && !kept() && !failed()}>
        <Text testID="sharing-loading" tone="fg2">Reading who you share this TIN with…</Text>
      </If>
      <If when={kept()?.shares.length === 0}>
        <Text testID="sharing-nobody" tone="fg2">You share this TIN with nobody.</Text>
      </If>
      <Each of={kept()?.shares ?? []} key={(share) => share.id}>
        {(share) => (
          <Card testID={`sharing-${share().id}`} class="gap-4 py-4">
            <View class="w-full">
              <Text variant="control">{share().email}</Text>
              <Text variant="meta" tone="fg2">{`${roleLine(share())} · since ${shortDate(new Date(share().since * 1000).toISOString())}`}</Text>
            </View>
            <If when={share().view !== null && on()}>
              <View class="w-full gap-2">
                <Text variant="meta" tone="fg2">What this account may view of your returns</Text>
                <RadioGroup
                  testID={`sharing-${share().id}-view`}
                  value={share().view}
                  options={VIEWS.map((v) => ({ ...v, disabled: sharesSaving() !== null, hint: v.value === "forms" && share().view === "forms" ? share().forms.join(", ") : undefined }))}
                  onChange={(view) => pick(share(), view as ReturnsView)}
                />
              </View>
              <If when={share().view === "forms"}>
                <View class="flex-row">
                  <AppButton testID={`sharing-${share().id}-change`} size="sm" label="Change the forms" disabled={sharesSaving() !== null} onPress={() => choose(share())} />
                </View>
              </If>
            </If>
          </Card>
        )}
      </Each>
      <If when={id() && website()}>
        <View class="w-full gap-2">
          <Text variant="meta" tone="fg2">On My TINs you share with another account, end a share or change who may file.</Text>
          <View class="flex-row">
            <AppButton testID="sharing-my-tins" label="Open My TINs" onPress={() => openAction(website() as string)} />
          </View>
        </View>
      </If>
      <Sheet
        testID="sharing-forms"
        title={`Forms ${choosing()?.email ?? ""} may view`}
        open={choosing() !== null}
        onOpenChange={(open) => !open && choosing.set(null)}
        footer={<AppButton testID="sharing-forms-save" variant="primary" block label="Save" disabled={ticked().length === 0} onPress={saveForms} />}
      >
        <View class="w-full gap-4">
          <Each of={groups()} key={(group) => group.title}>
            {(group) => (
              <View class="w-full gap-2">
                <Text variant="metaStrong" tone="fg2">{group().title}</Text>
                  <ListGroup>
                    <Each of={group().codes} key={(code) => code}>
                      {(code) => (
                        <CheckRow testID={`sharing-form-${code()}`} label={`${code()} ${title(code())}`} checked={ticked().includes(code())} onChange={() => ticked.set(toggled(ticked(), code()))}>
                          <View class="shrink-0" style={{ width: 68 }}>
                            <Code>{code()}</Code>
                          </View>
                          <NameCell title={title(code())} />
                        </CheckRow>
                      )}
                    </Each>
                  </ListGroup>
              </View>
            )}
          </Each>
        </View>
      </Sheet>
    </View>
  );
}
