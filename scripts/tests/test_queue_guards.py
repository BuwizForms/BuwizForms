"""A return enters the filing queue only through the checked paths.

Reads the Rust sources, so it runs with the quick checks and needs no build. What the paths do with a real return is
tested in Rust; this pins that no path loses its gate and that no new path appears unseen.
"""

from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[2]

SCREEN = "crates/bir-app-api/src/screen_form_module.rs"
PAGE = "crates/bir-app-api/src/bir_module.rs"
AGENT = "crates/bir-app-api/src/agent/session.rs"

SAVE = re.compile(r"\.\s*save_queued_(?:queueable|2551q_draft_and_election|1601c_draft)\s*(?:::\s*<[^>]*>\s*)?\(")
FUNCTION = re.compile(r"^([ \t]*)(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)", re.MULTILINE)


def without_test_items(text):
    """Drop every `#[cfg(test)]` item, whether a module, a function or one line. rustfmt closes an item at its own indent."""
    kept, lines, at = [], text.splitlines(), 0
    while at < len(lines):
        line = lines[at]
        if not re.match(r"\s*#\[cfg\(test\)\]\s*$", line):
            kept.append(line)
            at += 1
            continue
        indent = len(line) - len(line.lstrip())
        at += 1
        while at < len(lines) and re.match(r"\s*(#\[|//)", lines[at]):
            at += 1
        while at < len(lines):
            line = lines[at]
            at += 1
            if line.strip() and len(line) - len(line.lstrip()) == indent and line.rstrip().endswith(("}", ";", ",")):
                break
    return "\n".join(kept) + "\n"


def without_comments(text):
    return re.sub(r"^[ \t]*//.*$", "", text, flags=re.MULTILINE)


def production(path):
    """The file's code without its test modules and without its comment lines."""
    return without_comments(without_test_items((ROOT / path).read_text(encoding="utf-8")))


def compact(text):
    return re.sub(r"\s+", "", text)


def functions(source):
    """(name, text) of each outermost function, from its `fn` to the closing brace at the same indent (rustfmt's)."""
    at = 0
    while found := FUNCTION.search(source, at):
        first_line = source[found.start():].split("\n", 1)[0]
        close = re.compile(rf"^{found.group(1)}\}}$", re.MULTILINE).search(source, found.end())
        one_line = first_line.rstrip().endswith((";", "}"))
        at = found.start() + len(first_line) if one_line or not close else close.end()
        yield found.group(2), source[found.start():at]


def body(source, name):
    found = [text for function, text in functions(source) if function == name]
    if len(found) != 1:
        raise AssertionError(f"expected one function {name}, found {len(found)}")
    return compact(found[0])


def queue_writers(source):
    return sorted(name for name, text in functions(source) for _ in SAVE.finditer(text))


class QueueGuards(unittest.TestCase):
    maxDiff = None

    def assert_in_order(self, text, needles):
        at = 0
        for needle in needles:
            found = text.find(needle, at)
            self.assertGreaterEqual(found, 0, f"`{needle}` is missing, or stands before the step it must follow")
            at = found + len(needle)

    def test_the_form_screen_asks_the_table_then_queues_then_saves(self):
        self.assert_in_order(body(production(SCREEN), "screen_form_queue"), [
            "never_filed(&code)", "if!bir_core::forms::can_queue_for_submission(&code){returnErr(",
            ".queue(bir_core::filing_queue::QueueAuthSource::Gui)", ".save_queued_queueable(&typed)"])

    def test_the_form_page_asks_the_table_then_queues_then_saves(self):
        text = body(production(PAGE), "queue_form_draft")
        gate = ["never_filed(&form_code)", "if!bir_core::forms::can_queue_for_submission(&form_code){returnErr("]
        self.assert_in_order(text, [*gate, ".transition_to_queued()", ".save_queued_2551q_draft_and_election(&draft)",
                                    ".transition_to_queued()", ".save_queued_1601c_draft(&draft)",
                                    ".queue(bir_core::filing_queue::QueueAuthSource::Gui)",
                                    ".save_queued_queueable(&draft)"])

    def test_the_assistant_asks_the_table_then_queues_then_saves(self):
        self.assert_in_order(body(production(AGENT), "queue_validated"), [
            "never_filed(code)", "if!bir_core::forms::can_queue_for_submission(code){returnErr(",
            "typed.transition_to_queued()", ".save_queued_2551q_draft_and_election(&typed)",
            "typed.transition_to_queued()", ".save_queued_1601c_draft(&typed)",
            "typed.queue(QueueAuthSource::AgentConfirm)", ".save_queued_queueable(&typed)"])

    def test_no_other_function_writes_to_the_queue(self):
        found = {}
        for root in ("crates/bir-app-api/src", "crates/bir-cli/src", "crates/bir-mcp/src", "nsh/src"):
            for path in sorted((ROOT / root).rglob("*.rs")):
                relative = path.relative_to(ROOT).as_posix()
                if "tests" in path.relative_to(ROOT / root).parts or path.name == "tests.rs":
                    continue
                writers = queue_writers(production(relative))
                if writers:
                    found[relative] = writers
        self.assertEqual(found, {
            SCREEN: ["screen_form_queue"],
            PAGE: ["queue_form_draft"] * 3,
            # The two test_ functions answer only in the test environment (the next test).
            AGENT: ["queue_validated"] * 3 + ["test_restore_hold", "test_stage_sent_return"],
        })

    def test_the_assistants_two_stage_calls_answer_only_in_the_test_environment(self):
        source = production(AGENT)
        for name in ("test_stage_sent_return", "test_restore_hold"):
            with self.subTest(name=name):
                text = body(source, name)
                refusal = text.find("existsonlyinthetestenvironment")
                self.assertGreaterEqual(refusal, 0)
                self.assertLess(refusal, text.index(".save_queued_"))

    def test_2550q_queues_the_way_every_form_does(self):
        text = body(production("crates/bir-core/src/forms/form_2550q.rs"), "transition_to_queued")
        self.assertIn("{super::queueable::QueueableForm::queue(self,QueueAuthSource::Gui)}", text)

    def test_the_worker_the_import_and_the_transport_name_no_2550q(self):
        for name in ("background_cron", "official_import", "transport"):
            with self.subTest(name=name):
                source = production(f"crates/bir-core/src/{name}.rs")
                self.assertGreater(len(source.strip()), 1000)
                self.assertIsNone(re.search(r"\b(?:Form2550QDraft|Form2550Q|form_2550q)\b", source))

    def test_the_reader_sees_a_queue_write_and_skips_a_test(self):
        source = "fn a() {\n  db.save_queued_queueable(&x);\n}\n#[cfg(test)]\nmod tests {\n  fn b() { db.save_queued_queueable(&x); }\n}\n"
        self.assertEqual(queue_writers(without_test_items(source)), ["a"])
        after = "#[cfg(test)]\nuse x::Y;\nfn a() {\n    db.save_queued_queueable(&x);\n}\n"
        self.assertEqual(queue_writers(without_test_items(after)), ["a"])
        nested = "fn a() {\n    fn b() {}\n    db.save_queued_queueable(&x);\n}\nfn c() {}\n"
        self.assertEqual(queue_writers(nested), ["a"])
        self.assertEqual(queue_writers("fn a() {\n  db\n    .save_queued_1601c_draft(&x);\n}\n"), ["a"])


if __name__ == "__main__":
    unittest.main()
