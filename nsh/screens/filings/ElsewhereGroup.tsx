// The group "Filed on another device" under Filings' board or list: what Buwiz has on record of the taxpayer in view (every branch of it)
// that this device did not send, newest period first. The return itself is on the other device; one that came along and does not match what the
// BIR has shows the BIR's copy. A send of this account
// that broke off can be marked as not arrived, after a question. Nothing to draw until there is a row.
import { computed, signal, View } from "nsh";
import { bir } from "../../bir";
import { errorText } from "../../lib/errors";
import { app, store } from "../../shell";
import { AppButton, Chip, Dialog, Line, ListGroup, ListRow, Text } from "../../ui";
import { FiledBoxes } from "./FiledBoxes";
import { type ElsewhereEntry, type ElsewhereLine, elsewhereLines } from "./elsewhere";

function ElsewhereRow(props: { line: ElsewhereLine; onClear: () => void; onFile: () => void }) {
  const id = () => `elsewhere-${props.line.id}`;
  return (
    <ListRow testID={id()}>
      <View class="min-w-0 flex-1 gap-0.5">
        <View class="w-full flex-row flex-wrap items-center gap-x-2 gap-y-1">
          <Line testID={`${id()}-title`} variant="emph">{props.line.title}</Line>
          <Chip testID={`${id()}-state`} label={props.line.chip.label} tone={props.line.chip.tone} />
          <If when={props.line.amended}>
            <Chip testID={`${id()}-amended`} label="Amended" />
          </If>
        </View>
        <Text testID={`${id()}-meta`} variant="meta" tone="fg3">
          {props.line.branch ? `${props.line.branch} · ${props.line.meta}` : props.line.meta}
        </Text>
        <If when={props.line.note}>
          <Text testID={`${id()}-note`} variant="meta" tone="fg2">{props.line.note}</Text>
        </If>
        <If when={props.line.file}>
          <View class="mt-2 flex-row">
            <AppButton testID={`${id()}-file`} label="View the BIR's copy" onPress={props.onFile} />
          </View>
        </If>
        <If when={props.line.canClear}>
          <View class="mt-2 flex-row">
            <AppButton testID={`${id()}-clear`} label="It did not arrive" onPress={props.onClear} />
          </View>
        </If>
      </View>
    </ListRow>
  );
}

/** The group for the taxpayer in view, or nothing. */
export function ElsewhereGroup() {
  const asked = signal<string | null>(null);
  const busy = signal(false);
  const shown = signal<{ id: string; title: string } | null>(null);
  const entries = computed<ElsewhereEntry[]>(() => {
    const t = app.taxpayer();
    return t ? t.branches.flatMap((b) => store.filedElsewhere(b.tin).map((row) => ({ row, branch: b.is_head_office ? "" : b.name }))) : [];
  });
  // The catalog (each form's frequency, which names a period) is not read while there is nothing to name.
  const lines = computed(() => (entries().length ? elsewhereLines(entries(), store.catalog()) : []));
  const close = () => {
    if (!busy()) asked.set(null);
  };
  const clear = async () => {
    const id = asked();
    if (!id || busy()) return;
    busy.set(true);
    try {
      await bir.filing_not_arrived(id);
      store.bump("filing_not_arrived");
      app.toast("Marked as not arrived. You can file the return again.", "check");
      asked.set(null);
    } catch (error) {
      app.toast(errorText(error), "triangle-alert");
    } finally {
      busy.set(false);
    }
  };
  return (
    <If when={lines().length > 0}>
      <View testID="filings-elsewhere" class="mt-8 w-full">
        <View class="w-full flex-row items-center gap-2">
          <Text testID="filings-elsewhere-title" variant="title">Filed on another device</Text>
          <Chip testID="filings-elsewhere-count" label={String(lines().length)} />
        </View>
        <Text testID="filings-elsewhere-note" variant="meta" tone="fg2" class="mt-1 mb-3">
          {`What Buwiz has on record for ${app.taxpayer()?.name ?? ""}. The returns themselves are on the device that sent them.`}
        </Text>
        <ListGroup testID="filings-elsewhere-list">
          <Each of={lines()} key={(l) => l.id}>
            {(l) => <ElsewhereRow line={l()} onClear={() => asked.set(l().id)} onFile={() => shown.set({ id: l().id, title: l().title })} />}
          </Each>
        </ListGroup>
        <FiledBoxes filing={shown()} onClose={() => shown.set(null)} />
        <Dialog testID="elsewhere-ask" width={420} open={asked() !== null} onOpenChange={(open) => !open && close()}>
          <View class="gap-3 p-5">
            <Text testID="elsewhere-ask-title" variant="title">Did the BIR's email arrive?</Text>
            <Text variant="control">
              Look for the BIR's confirmation email, in the spam folder too. If it came, the return is filed: do not send it again. If it never
              came, you can file the return again.
            </Text>
            <AppButton testID="elsewhere-ask-yes" variant="primary" block disabled={busy()} label="No, it never arrived" onPress={() => void clear()} />
            <AppButton testID="elsewhere-ask-cancel" block label="Cancel" onPress={close} />
          </View>
        </Dialog>
      </View>
    </If>
  );
}
