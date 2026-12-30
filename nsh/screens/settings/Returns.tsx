// Settings > Account > Returns on your account: whether the account keeps the returns, how many it has, what waits and why, and the way to
// stop. Only where the account's server offers it.
import { signal, View } from "nsh";
import { errorText } from "../../lib/errors";
import { store } from "../../shell/store";
import { AppButton, Card, deviceCopy, Dialog, SettingRow, Switch, Text } from "../../ui";
import { keptLine, waitingLines } from "../returns/online";
import { Labeled } from "./parts";

export function ReturnsBlock() {
  return (
    <If when={store.returnsOnline().offered}>
      <Labeled label="Returns on your account" testID="settings-returns-heading">
        <ReturnsCard />
      </Labeled>
    </If>
  );
}

function ReturnsCard() {
  const state = () => store.returnsOnline();
  const stopping = signal(false);
  const deleting = signal(false);
  const busy = signal(false);
  const failed = signal("");
  const keep = async (on: boolean, deleteKept: boolean) => {
    stopping.set(false);
    deleting.set(false);
    if (busy()) return;
    busy.set(true);
    failed.set("");
    try {
      await store.writeAsync("keep_returns_online", on, deleteKept);
    } catch (error) {
      failed.set(errorText(error));
    }
    busy.set(false);
  };
  return (
    <Card testID="settings-returns">
      <SettingRow testID="settings-returns-row" title="Have my returns on all my devices" hint={deviceCopy(keptLine(state()))}>
        <Switch
          testID="settings-returns-switch"
          label="Have my returns on all my devices"
          checked={state().on}
          disabled={busy() || !(state().on || state().can_start)}
          onChange={(on) => (on ? void keep(true, false) : stopping.set(true))}
        >
          <></>
        </Switch>
      </SettingRow>
      <If when={!state().on && state().kept > 0}>
        <SettingRow testID="settings-returns-left" title="Returns still on your account" hint="The returns on your devices stay.">
          <AppButton testID="settings-returns-left-delete" size="sm" variant="danger" label="Delete them" disabled={busy()} onPress={() => deleting.set(true)} />
        </SettingRow>
      </If>
      <If when={failed() || waitingLines(state()).length > 0}>
        <View testID="settings-returns-waiting" class="w-full gap-1 border-t border-border py-3.5">
          <If when={failed()}>
            <Text testID="settings-returns-failed" variant="meta" tone="danger">{failed()}</Text>
          </If>
          <Each of={waitingLines(state())} key={(line) => line}>
            {(line) => <Text variant="meta" tone="fg2">{deviceCopy(line())}</Text>}
          </Each>
        </View>
      </If>
      <Dialog testID="settings-returns-stop" width={420} open={stopping()} onOpenChange={(open) => !open && stopping.set(false)}>
        <View class="gap-3 p-5">
          <View class="gap-1">
            <Text variant="title">Stop keeping your returns on your account?</Text>
            <Text variant="meta" tone="fg2">The returns on your devices stay. New changes stay on the device you make them on.</Text>
          </View>
          <AppButton testID="settings-returns-stop-delete" variant="danger" block label="Stop and delete them from my account" onPress={() => void keep(false, true)} />
          <AppButton testID="settings-returns-stop-leave" block label="Stop and leave what is there" onPress={() => void keep(false, false)} />
          <AppButton testID="settings-returns-stop-cancel" variant="ghost" block label="Cancel" onPress={() => stopping.set(false)} />
        </View>
      </Dialog>
      <Dialog testID="settings-returns-delete" width={420} open={deleting()} onOpenChange={(open) => !open && deleting.set(false)}>
        <View class="gap-3 p-5">
          <View class="gap-1">
            <Text variant="title">Delete the returns on your account?</Text>
            <Text variant="meta" tone="fg2">The returns on your devices stay. This cannot be undone.</Text>
          </View>
          <AppButton testID="settings-returns-delete-yes" variant="danger" block label="Delete them from my account" onPress={() => void keep(false, true)} />
          <AppButton testID="settings-returns-delete-cancel" block label="Cancel" onPress={() => deleting.set(false)} />
        </View>
      </Dialog>
    </Card>
  );
}
