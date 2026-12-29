// The returns that the owner of a shared TIN shows to this account: a list, each opening on the form page to be read and printed. They are
// read from the account when the page opens and are never saved on this device.
import { computed, effect, signal, untracked, View } from "nsh";
import { formatTin } from "../../lib/format";
import { app, store } from "../../shell";
import { AppButton, Chip, EmptyRow, Icon, Line, ListGroup, ListRow, MetaLine, PageHeader, Text, TextField } from "../../ui";
import { loadOwnerReturns, ownerReturnsError, ownerReturnsOf, ownerReturnsRow } from "./ownerReturnState";
import { OWNER_RETURNS_LINE, type OwnerReturnLine, ownerReturnLines } from "./ownerReturnLines";

/** How many lines show at first, and how many more each press adds. */
const STEP = 50;

export function OwnerReturns() {
  // Its value alone, so that a new read of the TINs does not read the returns again.
  const id = computed(() => ownerReturnsRow()?.profile_id ?? null);
  effect(() => {
    const row = id();
    if (row) untracked(() => void loadOwnerReturns(row));
  });
  const kept = () => (id() ? ownerReturnsOf(id() as string) : null);
  const failed = () => (id() ? ownerReturnsError(id() as string) : "");
  const search = signal("");
  const shown = signal(STEP);
  const lines = computed(() => ownerReturnLines(kept() ?? [], store.catalog(), search()));
  const open = (line: OwnerReturnLine) =>
    app.openReturn({
      tin: app.branch()?.tin ?? "", code: line.form, year: line.year, period: line.period, mode: "owner_return", ownerReturn: { profileId: id() as string, id: line.id },
    });
  return (
    <View testID="owner-returns" class="w-full gap-4">
      <PageHeader title="The owner's returns" meta={<MetaLine parts={[app.branch()?.name ?? "", formatTin(app.branch()?.tin ?? "")]} />} lede={OWNER_RETURNS_LINE} />
      <If when={failed()}>
        <View class="w-full flex-row flex-wrap items-center gap-3">
          <Text testID="owner-returns-failed" tone="danger" class="min-w-0 flex-1">{failed()}</Text>
          <AppButton testID="owner-returns-retry" size="sm" label="Try again" onPress={() => void loadOwnerReturns(id() as string)} />
        </View>
      </If>
      <If when={!kept() && !failed()}>
        <Text testID="owner-returns-loading" tone="fg2">Reading the owner's returns…</Text>
      </If>
      <If when={kept()}>
        <If when={(kept()?.length ?? 0) > 10}>
          <TextField testID="owner-returns-search" value={search()} onChange={search.set} placeholder="Search returns" accessibilityLabel="Search returns" />
        </If>
        <ListGroup testID="owner-returns-list">
          <If when={lines().length === 0}>
            <EmptyRow testID="owner-returns-empty" text={search() ? "No return matches." : "The owner has no return of these forms on their account yet."} />
          </If>
          <Each of={lines().slice(0, shown())} key={(line) => line.id}>
            {(line) => (
              <ListRow testID={`owner-return-${line().id}`} accessibilityLabel={`${line().title}, ${line().chip.label}`} onPress={() => open(line())}>
                <View class="min-w-0 flex-1 gap-0.5">
                  <View class="flex-row flex-wrap items-center gap-2">
                    <Line variant="emph">{line().title}</Line>
                    <Chip label={line().chip.label} tone={line().chip.tone} />
                  </View>
                  <Text variant="meta" tone="fg2">{line().meta}</Text>
                </View>
                <Icon name="chevron-right" size={16} tone="fg3" />
              </ListRow>
            )}
          </Each>
        </ListGroup>
        <If when={lines().length > shown()}>
          <View class="flex-row">
            <AppButton testID="owner-returns-more" label={`Show ${Math.min(STEP, lines().length - shown())} more`} onPress={() => shown.set(shown() + STEP)} />
          </View>
        </If>
      </If>
    </View>
  );
}
