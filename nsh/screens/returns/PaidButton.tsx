// "Mark as paid" and its undo, on a return that the BIR confirmed: on the form page and on its card in Filings. The person's own word; it
// proves no payment.
import { app } from "../../shell";
import { errorText } from "../../lib/errors";
import { store } from "../../shell/store";
import { AppButton } from "../../ui";

/** Whether a return of this status can be marked. A taxpayer client's session only reads. */
export const canMarkPaid = (status: string): boolean => (status === "Confirmed" || status === "Paid") && store.scopeRoot() === null;

export function PaidButton(props: { id: number; status: string; testID: string; onMarked?: () => void }) {
  const mark = () => {
    try {
      store.write("set_return_paid", props.id, props.status !== "Paid");
      props.onMarked?.();
    } catch (error) {
      app.toast(errorText(error), "triangle-alert");
    }
  };
  return (
    <If when={canMarkPaid(props.status)}>
      <AppButton testID={props.testID} size="sm" icon={props.status === "Paid" ? undefined : "banknote"} label={props.status === "Paid" ? "Mark as unpaid" : "Mark as paid"} onPress={mark} />
    </If>
  );
}
