"""Filesystem safety, OCR geometry, and native-tool preflight regressions."""

from .common import *  # noqa: F403


class ConfigurationFilesystemAndOcrTests(TemporaryTree):
    def test_filesystem_rule_parser_rejects_unsafe_or_incomplete_checks(self):
        from ui_verification.scenario_validation import _parse_filesystem_rule

        invalid = [
            {
                "name": "escape",
                "root": "workspace",
                "kind": "path_exists",
                "path": "../outside",
            },
            {
                "name": "missing_min",
                "root": "workspace",
                "kind": "changed_files_min_count",
            },
            {
                "name": "bad_sql",
                "root": "app",
                "kind": "sqlite_min_rows",
                "path": "history/**/*.sqlite3",
                "min_count": 1,
                "table": "version_records; DROP TABLE x",
            },
            {
                "name": "bad_delta",
                "root": "app",
                "kind": "sqlite_row_delta_min",
                "path": "history/**/*.sqlite3",
                "table": "version_records",
            },
        ]
        for check in invalid:
            with self.subTest(check=check):
                with self.assertRaises(verify.VerificationError):
                    _parse_filesystem_rule(check, "scenario")

    def test_workspace_snapshot_ignores_broken_links(self):
        workspace = self.root / "workspace"
        workspace.mkdir()
        (workspace / "Auto").write_bytes(b"managed")
        (workspace / "Global").symlink_to(workspace / "missing")
        (workspace / "Archive").mkdir()
        (workspace / "Archive/secret").write_bytes(b"managed")
        snapshot = verify.workspace_file_snapshot(workspace)
        self.assertEqual(set(snapshot), {"Archive/secret", "Auto"})
        self.assertEqual(
            snapshot["Auto"]["sha256"], hashlib.sha256(b"managed").hexdigest()
        )

    def test_dynamic_workspace_file_is_created_without_following_links(self):
        workspace = self.root / "workspace"
        workspace.mkdir()
        written = verify.write_workspace_file(workspace, "RuntimeAdded", "managed")
        self.assertEqual(written["path"], "RuntimeAdded")
        self.assertEqual((workspace / "RuntimeAdded").read_text(), "managed")
        with self.assertRaises(verify.VerificationError):
            verify.write_workspace_file(workspace, "Global", "excluded")

    def test_click_text_geometry_selects_the_query_words_not_whole_line(self):
        tsv = "\n".join(
            (
                "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext",
                "5\t1\t1\t1\t1\t1\t10\t20\t40\t18\t95\tStudio",
                "5\t1\t1\t1\t1\t2\t60\t20\t42\t18\t94\tFiles",
                "5\t1\t1\t1\t1\t3\t116\t20\t70\t18\t93\tChanges",
            )
        )
        commands = mock.Mock(spec=verify.Commands)
        driver = NativeX11Driver(commands)
        with mock.patch.object(driver, "_invoke", return_value=tsv):
            located = driver.locate_text(
                self.root / "synthetic.png",
                "eng",
                "Files",
                "contains",
                0,
            )
        self.assertEqual(located["chosen"]["bounds"], [60, 20, 42, 18])
        self.assertEqual(located["chosen"]["line_bounds"], [10, 20, 176, 18])

    def test_click_text_exact_selects_multiword_control_and_prefix_selects_phrase(
        self,
    ):
        rows = [
            "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\t"
            "left\ttop\twidth\theight\tconf\ttext",
        ]
        for line_num, text in enumerate(("Max All", "Max All 99"), start=1):
            for word_num, word in enumerate(text.split(), start=1):
                left = 10 + (word_num - 1) * 60
                rows.append(
                    f"5\t1\t1\t1\t{line_num}\t{word_num}\t{left}\t20\t"
                    f"50\t18\t95\t{word}"
                )
        commands = mock.Mock(spec=verify.Commands)
        driver = NativeX11Driver(commands)
        with mock.patch.object(driver, "_invoke", return_value="\n".join(rows)):
            exact = driver.locate_text(
                self.root / "synthetic.png", "eng", "Max All", "exact", 0
            )
            prefix = driver.locate_text(
                self.root / "synthetic.png", "eng", "Max All", "prefix", 0
            )
        self.assertEqual(exact["chosen"]["bounds"], [10, 20, 110, 18])
        self.assertEqual(prefix["chosen"]["bounds"], [10, 20, 110, 18])

    def test_click_text_groups_ocr_fragments_that_share_a_visual_row(self):
        tsv = "\n".join(
            (
                "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\t"
                "left\ttop\twidth\theight\tconf\ttext",
                "5\t1\t7\t1\t1\t1\t23\t157\t60\t17\t96\tConvoy",
                "5\t1\t7\t1\t2\t1\t89\t157\t63\t17\t96\tStorage",
            )
        )
        commands = mock.Mock(spec=verify.Commands)
        driver = NativeX11Driver(commands)
        with mock.patch.object(driver, "_invoke", return_value=tsv):
            located = driver.locate_text(
                self.root / "synthetic.png",
                "eng",
                "Convoy Storage",
                "exact",
                0,
            )
        self.assertEqual(located["chosen"]["bounds"], [23, 157, 129, 17])

    def test_write_json_replaces_atomically_and_cleans_up_on_failure(self):
        target = self.root / "report.json"
        verify.write_json(target, {"ok": True})
        self.assertEqual(json.loads(target.read_text(encoding="utf-8")), {"ok": True})

        original = target.read_text(encoding="utf-8")
        with mock.patch(
            "ui_verification.report.os.fsync", side_effect=OSError("disk full")
        ):
            with self.assertRaises(OSError):
                verify.write_json(target, {"ok": False})
        # The previous complete report survives a failed write and no temp file leaks.
        self.assertEqual(target.read_text(encoding="utf-8"), original)
        self.assertEqual(
            [p.name for p in target.parent.iterdir() if p.name.endswith(".tmp")],
            [],
        )

    def test_native_tool_paths_are_hashed_and_ocr_packs_are_required(self):
        executables = {}
        for name in ("xdotool", "import", "tesseract"):
            path = self.root / name
            path.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
            path.chmod(0o755)
            executables[name] = path
        driver = NativeX11Driver(verify.Commands())
        driver.configure_tools(
            verify.Options(
                fixture_dir=self.source,
                xdotool_path=executables["xdotool"],
                import_path=executables["import"],
                tesseract_path=executables["tesseract"],
                ocr_language="eng",
            )
        )
        driver.configure_ocr_languages({"eng", "chi_sim+eng"})

        def invoke(name, arguments, **kwargs):
            if name == "tesseract" and arguments == ["--list-langs"]:
                return "List of available languages in fixture:\neng\nchi_sim\n"
            return f"{name} version fixture"

        with mock.patch.object(sys, "platform", "linux"), mock.patch.dict(
            os.environ, {"DISPLAY": ":99"}
        ), mock.patch.object(driver, "_invoke", side_effect=invoke):
            driver.preflight()
        self.assertEqual(
            driver.tool_report["xdotool"]["path"],
            str(executables["xdotool"].resolve()),
        )
        self.assertEqual(
            driver.tool_report["tesseract"]["languages"],
            ["chi_sim", "eng"],
        )

        driver.configure_ocr_languages({"jpn+eng"})
        with mock.patch.object(sys, "platform", "linux"), mock.patch.dict(
            os.environ, {"DISPLAY": ":99"}
        ), mock.patch.object(driver, "_invoke", side_effect=invoke):
            with self.assertRaisesRegex(verify.NotVerified, "jpn"):
                driver.preflight()
