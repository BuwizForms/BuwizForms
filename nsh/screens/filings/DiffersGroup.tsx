// The group "Choose which one to keep" over Filings' board or list: a return that was changed on two devices, two of one period, or one that
// is gone from the account while this device still has it, or a year's tax facts that two devices changed. Each asks one question; nothing
// is replaced before the answer.
import { computed, signal, View } from "nsh";
import type { ReturnRow } from "../../bir";
import { errorText } from "../../lib/errors";
import { app, store } from "../../shell";
import { AppButton, Chip, deviceCopy, Dialog, Line, ListGroup, ListRow, Text } from "../../ui";
import { type DiffersText, differsText } from "../returns/differs";
import { returnsToChoose, yearsToChoose } from "../returns/waiting";
import { yearDiffersText } from "../returns/yearDiffers";
import { type FormIndex, returnTitle, whoLine } from "./model";

interface Differ {
  id: string;
  name: string;
  who: string;
  text: Omit<DiffersText, "other"> & { other: DiffersText["other"] | null };
  /** The answer: what is here, or the other one. */
  settle(here: boolean): void;
}

function years(): Differ[] {
  return yearsToChoose().map(({ d, who }) => {
    const settle = (here: boolean) => store.write("settle_year", d.tin, d.year, d.version, here);
    return { id: `${d.tin}-${d.year}`, name: `Tax facts of ${d.year}`, who, text: yearDiffersText(d), settle };
  });
}

export function DiffersGroup(props: { rows: ReturnRow[]; index: FormIndex }) {
  const asked = signal<string | null>(null);
  const list = computed<Differ[]>(() => [
    ...returnsToChoose(props.rows).map(({ d, row }) => {
      const name = returnTitle(props.index, row);
      const settle = (here: boolean) => store.write("settle_return", d.return_id, d.version, here);
      return { id: d.return_id, name, who: whoLine(row), text: differsText(d, row, name), settle };
    }),
    ...years(),
  ]);
  const open = () => list().find((d) => d.id === asked());
  const keep = (here: boolean) => {
    const d = open();
    asked.set(null);
    if (!d) return;
    try {
      d.settle(here);
      app.toast("Saved. Your other devices follow.", "check");
    } catch (error) {
      app.toast(errorText(error), "triangle-alert");
    }
  };
  return (
    <If when={list().length > 0}>
      <View testID="filings-differs" class="mt-6 w-full">
        <View class="mb-3 w-full flex-row items-center gap-2">
          <Text testID="filings-differs-title" variant="title">Choose which one to keep</Text>
          <Chip testID="filings-differs-count" label={String(list().length)} tone="warning" />
        </View>
        <ListGroup testID="filings-differs-list">
          <Each of={list()} key={(d) => d.id}>
            {(d) => (
              <ListRow testID={`differs-${d().id}`}>
                <View class="min-w-0 flex-1 gap-0.5">
                  <Line variant="emph">{d().name}</Line>
                  <Line variant="meta" tone="fg3">{d().who}</Line>
                  <Text variant="meta" tone="fg2">{deviceCopy(d().text.line)}</Text>
                </View>
                <AppButton testID={`differs-${d().id}-choose`} label="Choose" size="sm" onPress={() => asked.set(d().id)} />
              </ListRow>
            )}
          </Each>
        </ListGroup>
        <Dialog testID="differs-ask" width={420} open={open() !== undefined} onOpenChange={(shown) => !shown && asked.set(null)}>
          <If when={open()}>
            {(d) => (
              <View class="gap-3 p-5">
                <View class="gap-1">
                  <Text testID="differs-ask-title" variant="title">{deviceCopy(d().text.title)}</Text>
                  <Text variant="meta" tone="fg2">{deviceCopy(d().text.body)}</Text>
                </View>
                <AppButton testID="differs-ask-here" block label={deviceCopy(d().text.here.label)} hint={d().text.here.hint} onPress={() => keep(true)} />
                <If when={d().text.other}>
                  {(other) => <AppButton testID="differs-ask-other" block label={other().label} hint={other().hint} onPress={() => keep(false)} />}
                </If>
                <AppButton testID="differs-ask-cancel" variant="ghost" block label="Not now" onPress={() => asked.set(null)} />
              </View>
            )}
          </If>
        </Dialog>
      </View>
    </If>
  );
}
