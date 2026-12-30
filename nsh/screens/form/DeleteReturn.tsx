// "Delete this return", under the last part of the form page: here and on every device of the account. Shown while the account keeps the
// returns, on a saved or filed return that is not in the queue. It asks first.
import { signal, View } from "nsh";
import { type Frequency, periodLabel } from "../../lib/periods";
import { store } from "../../shell/store";
import { AppButton, Dialog, Text } from "../../ui";
import { deleteLines } from "../returns/online";
import type { FormSession } from "./session";

export function DeleteReturn(props: { s: FormSession; onDeleted: () => void }) {
  const s = props.s;
  const asking = signal(false);
  const name = () => {
    const t = s.target();
    return `${t.formCode} · ${periodLabel((s.schema?.freq ?? "") as Frequency, t.year, t.period)}`;
  };
  const filed = () => s.header().status !== "Draft";
  const remove = () => {
    asking.set(false);
    if (s.deleteReturn()) props.onDeleted();
  };
  return (
    <If when={store.returnsOnline().on && s.canDelete()}>
      <View class="mt-6 items-start">
        <AppButton testID="fp-delete" label="Delete this return" icon="trash" variant="ghost" size="sm" onPress={() => asking.set(true)} />
      </View>
      <Dialog testID="fp-delete-confirm" width={420} open={asking()} onOpenChange={(open) => !open && asking.set(false)}>
        <View class="gap-3 p-5">
          <View class="gap-1">
            <Text variant="title">Delete this return?</Text>
            {() => deleteLines(name(), filed()).map((line) => <Text variant="meta" tone="fg2">{line}</Text>)}
          </View>
          <AppButton testID="fp-delete-yes" variant="danger" block label="Delete on all my devices" onPress={remove} />
          <AppButton testID="fp-delete-cancel" block label="Cancel" onPress={() => asking.set(false)} />
        </View>
      </Dialog>
    </If>
  );
}
