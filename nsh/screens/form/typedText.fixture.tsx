// The entry typedText.test.tsx opens: the form page's typing boxes over stand-in signals, and two buttons that write as the return
// does while a box has the keys. Tests only; nothing imports it.
import { mount, Scroll, signal, View } from "nsh";
import { IconButton, Text } from "../../ui";
import type { SchemaField } from "./contract";
import { FieldControl } from "./controls/index";
import { mockBox, mockField, narrowNow, reports } from "./controls/mock";
import { PeriodField } from "./periodField";
import type { OnePeriod } from "./schema";
import type { FormSession } from "./session";

const f = (k: string, l: string, t: SchemaField["t"], more: Partial<SchemaField> = {}): SchemaField => ({ k, l, t, ...more });

function App() {
  const log = reports();
  const boxes = [
    mockField(log, f("name", "Registered name", "text", { m: 40 }), { value: "Juana" }),
    mockField(log, f("email", "Email", "email")),
    mockField(log, f("phone", "Phone", "phone")),
    mockField(log, f("count", "Attached sheets", "int", { m: 4 }), { value: "2" }),
    mockField(log, f("rate", "Tax rate", "pct"), { value: "8" }),
    mockField(log, f("amount", "Gross receipts", "money"), { value: "1200.00" }),
    mockField(log, f("tin", "Signatory TIN", "text", { m: 14 })),
    mockField(log, f("day", "Date paid", "date")),
  ];
  // A period whose year is locked: the month alone is typed.
  const month = mockBox({ value: "03" });
  const year = mockBox({ value: "2026", locked: true });
  const whole = mockBox({ value: "03/2026" });
  const period = { periodKey: "month#period", month: f("month", "Month", "text"), year: f("year", "Year", "text") } as OnePeriod;
  const setMonth = (m: number) => {
    month.value.set(String(m).padStart(2, "0"));
    whole.value.set(`${String(m).padStart(2, "0")}/2026`);
  };
  const left = signal(0);
  const session = {
    box: (k: string) => (k === "month" ? month : k === "year" ? year : whole).state,
    header: () => ({ editable: true }),
    calendarYearEnd: () => false,
    periodYear: () => 2026,
    periodLockReason: () => "",
    pickPeriodMonth: (_period: OnePeriod, m: number) => setMonth(m),
    focus: () => {},
    picked: () => {},
    blur: () => left.set(left() + 1),
  } as unknown as FormSession;
  // The answer to a check: every box is given the value it has.
  const answer = () => {
    for (const b of [...boxes.map((x) => x.mock), month, year, whole]) b.value.set(b.value());
  };
  // A write that is about something else of the same boxes: their marks change, their values do not.
  const mark = () => {
    for (const b of [...boxes.map((x) => x.mock), month]) b.invalid.set(!b.invalid());
    answer();
  };
  return (
    <Scroll class="flex-1 bg-background" contentClass="gap-2 p-3">
      <View class="flex-row gap-2">
        <IconButton icon="check" tooltip="Answer" testID="tt-answer" keepsFocus onPress={answer} />
        <IconButton icon="pencil" tooltip="Mark" testID="tt-mark" keepsFocus onPress={mark} />
        <IconButton icon="calendar" tooltip="July" testID="tt-july" keepsFocus onPress={() => setMonth(7)} />
      </View>
      <Text variant="cap">{`Month: ${month.value()}`}</Text>
      <Text variant="cap">{`Month left: ${left()}`}</Text>
      <PeriodField s={session} period={period} label="For the month" narrow={narrowNow} message="" invalid={false} />
      {boxes.map((b) => <FieldControl {...b} />)}
    </Scroll>
  );
}

mount(App);
