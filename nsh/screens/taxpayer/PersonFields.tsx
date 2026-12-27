// The boxes of an individual's name in parts, suffix and gender, on the New tax profile page and in the profile's edit.
import { View } from "nsh";
import { revealAndFocus } from "../../ui/focus";
import { Dropdown, Field, FieldCell, Switch, TextField } from "../../ui";
import { GENDERS, PERSON_LABELS, SUFFIXES, type PersonBoxes, type PersonKey } from "./person";

interface PersonProps {
  testID: string;
  boxes: PersonBoxes;
  onChange: (key: PersonKey, value: string) => void;
  focusField?: string;
}

function NameBox(props: { p: PersonProps; field: "first_name" | "middle_name" | "last_name" }) {
  const none = () => props.field === "middle_name" && props.p.boxes.no_middle_name === "yes";
  return (
    <FieldCell>
      <Field
        label={PERSON_LABELS[props.field]}
        switchLabel="No middle name"
        inheritSwitch={
          props.field === "middle_name" ? (
            <Switch testID={`${props.p.testID}-no_middle_name`} label="No middle name" checked={none()} onChange={(on) => props.p.onChange("no_middle_name", on ? "yes" : "")} />
          ) : undefined
        }
      >
        <TextField
          testID={`${props.p.testID}-${props.field}`}
          accessibilityLabel={PERSON_LABELS[props.field]}
          value={none() ? "" : props.p.boxes[props.field] ?? ""}
          onChange={(v) => props.p.onChange(props.field, v)}
          disabled={none()}
          inputRef={(r) => {
            if (props.p.focusField === props.field) revealAndFocus(r);
          }}
        />
      </Field>
    </FieldCell>
  );
}

function PickBox(props: { p: PersonProps; field: "name_suffix" | "gender" }) {
  return (
    <FieldCell>
      <Field label={PERSON_LABELS[props.field]}>
        <View class="w-full flex-row">
          <Dropdown
            testID={`${props.p.testID}-${props.field}`}
            label={PERSON_LABELS[props.field]}
            width={220}
            options={props.field === "gender" ? GENDERS : SUFFIXES}
            value={props.p.boxes[props.field] || null}
            onChange={(v) => props.p.onChange(props.field, v)}
          />
        </View>
      </Field>
    </FieldCell>
  );
}

export function PersonFields(props: PersonProps) {
  return (
    <>
      <NameBox p={props} field="first_name" />
      <NameBox p={props} field="middle_name" />
      <NameBox p={props} field="last_name" />
      <PickBox p={props} field="name_suffix" />
      <PickBox p={props} field="gender" />
    </>
  );
}
