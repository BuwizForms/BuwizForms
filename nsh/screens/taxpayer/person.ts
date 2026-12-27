// The person behind an individual's tax profile: the name in parts, suffix, gender, as the boxes hold them (text, "" for not
// answered). The registered name stays the name every form files: a new profile proposes it from the parts, and no part is ever
// taken from a registered name.
import type { PersonDetails } from "../../bir";

/** The boxes, in the order the BIR asks them. `no_middle_name` holds "yes" or "". */
export const PERSON_KEYS = ["first_name", "middle_name", "no_middle_name", "last_name", "name_suffix", "gender"] as const;
export type PersonKey = (typeof PERSON_KEYS)[number];
export type PersonBoxes = Partial<Record<string, string>>;

export const PERSON_LABELS = {
  first_name: "First name",
  middle_name: "Middle name",
  last_name: "Last name",
  name_suffix: "Suffix",
  gender: "Gender",
} as const;

export const SUFFIXES = [
  { value: "none", label: "None" },
  { value: "jr", label: "Jr." },
  { value: "sr", label: "Sr." },
  { value: "i", label: "I" },
  { value: "ii", label: "II" },
  { value: "iii", label: "III" },
];
export const GENDERS = [
  { value: "male", label: "Male" },
  { value: "female", label: "Female" },
];

/** A stored suffix or gender as it is shown; any other text as it is. */
export function shownPersonValue(field: string, value: string): string {
  const list = field === "name_suffix" ? SUFFIXES : field === "gender" ? GENDERS : [];
  return list.find((o) => o.value === value)?.label ?? value;
}

/** The boxes a profile's details fill. */
export function personBoxes(p: PersonDetails): Record<PersonKey, string> {
  return {
    first_name: p.first_name ?? "",
    middle_name: p.middle_name ?? "",
    no_middle_name: p.no_middle_name ? "yes" : "",
    last_name: p.last_name ?? "",
    name_suffix: p.name_suffix ?? "",
    gender: p.gender ?? "",
  };
}

/** The details the boxes say. */
export function personFrom(boxes: PersonBoxes): PersonDetails {
  const text = (key: PersonKey) => (boxes[key] ?? "").trim() || null;
  const none = boxes.no_middle_name === "yes";
  return {
    first_name: text("first_name"),
    middle_name: none ? null : text("middle_name"),
    no_middle_name: none,
    last_name: text("last_name"),
    name_suffix: text("name_suffix") as PersonDetails["name_suffix"],
    gender: text("gender") as PersonDetails["gender"],
  };
}

export const samePerson = (a: PersonDetails, b: PersonDetails) => PERSON_KEYS.every((key) => a[key] === b[key]);
export const personIsEmpty = (p: PersonDetails) => PERSON_KEYS.every((key) => !p[key]);
/** Every detail the BIR checks a personal TIN by, the birth date aside. */
export const personIsWhole = (p: PersonDetails) =>
  Boolean(p.first_name && (p.middle_name || p.no_middle_name) && p.last_name && p.name_suffix && p.gender);

/** "SANTOS, ANA REYES" from the parts, "" until the first and last names are there. */
export function proposedName(p: PersonDetails): string {
  if (!p.first_name || !p.last_name) return "";
  return `${p.last_name}, ${[p.first_name, p.middle_name].filter(Boolean).join(" ")}`;
}

/** What to say when a person's registered name does not start with the last name and a comma, or null. */
export function registeredNameNote(name: string, lastName: string | null): string | null {
  const typed = name.trim();
  if (!typed) return null;
  const comma = typed.indexOf(",");
  const before = typed.slice(0, Math.max(comma, 0)).trim().toUpperCase();
  if (before && (!lastName || before === lastName.trim().toUpperCase())) return null;
  return "Start with the last name and a comma, like SANTOS, ANA REYES. Some returns print what comes before the comma as the last name.";
}
