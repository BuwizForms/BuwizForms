// A date of the past on a profile, in the form page's date controls: the kit's DateField (typed MM/DD/YYYY or 08171990, a
// calendar, "May 17, 1990" once left) in a wide window, the kit's DateTouchField (a row and its date sheet) in the phone layout,
// as periodField.tsx does. The profile keeps ISO (YYYY-MM-DD); profileDateShown and profileDateStored (logic.ts) convert here.
// A day after today is not taken: the box goes back to the date it held and `onNote` gets the sentence for under it.
import { untracked, View } from "nsh";
import { DateField, DateTouchField, phoneLayout } from "../../ui";
import { revealAndFocus } from "../../ui/focus";
import { futureDateNote, profileDateProblem, profileDateShown, profileDateStored, realDate, todayText } from "./logic";

export function PastDate(props: {
  testID: string;
  label: string;
  /** The date as a refusal names it ("A birth date"). */
  noun: string;
  /** ISO, or the text as typed while it is no date. */
  value: string;
  error: boolean;
  /** A link came to set this date: the wide box takes the keys, the phone's sheet opens once. */
  focus?: boolean;
  onAutoOpened?: () => void;
  onChange: (value: string) => void;
  onNote: (note: string) => void;
  onLeft: () => void;
}) {
  const stored = () => props.value;
  const past = (v: string) => realDate(v) && v <= todayText();
  // The date the box goes back to: the last past day it held.
  let kept = untracked(() => (past(stored()) ? stored() : ""));
  const take = (typed: string) => {
    const v = profileDateStored(typed);
    props.onNote("");
    if (past(v)) kept = v;
    props.onChange(v);
  };
  const settle = () => {
    const v = stored();
    if (realDate(v) && !past(v)) {
      props.onChange(kept);
      props.onNote(futureDateNote(props.noun, kept));
    } else if (past(v)) kept = v;
    props.onLeft();
  };
  return (
    <If
      when={phoneLayout()}
      else={
        // The kit's DateField prints its own "Type the date as ..." under its box; the cell prints the same sentence, so the box is
        // clipped to its height and the sentence shows once (as FieldControl's DateBox does).
        <View class="h-8 min-w-0 overflow-hidden">
          <DateField
            testID={props.testID}
            accessibilityLabel={props.label}
            value={profileDateShown(stored())}
            max={todayText()}
            calendarStart={past(stored()) ? stored() : undefined}
            error={props.error}
            inputRef={(r) => {
              if (props.focus) revealAndFocus(r);
            }}
            onChange={take}
            onBlur={settle}
          />
        </View>
      }
    >
      <DateTouchField
        testID={props.testID}
        label={props.label}
        value={profileDateShown(stored())}
        start={past(stored()) ? stored() : todayText()}
        max={todayText()}
        error={props.error}
        validate={(text) => profileDateProblem(text, props.noun)}
        // A form's link to this date (TaxpayerPage: focusField) opens its sheet once, as the wide box takes the keys.
        autoOpen={props.focus}
        onAutoOpened={props.onAutoOpened}
        onChange={(text) => {
          take(text);
          settle();
        }}
      />
    </If>
  );
}
