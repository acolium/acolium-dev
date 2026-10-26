import tempfile
import unittest
from pathlib import Path

from test262_feature_report import (
    BUCKETS,
    FeatureBucket,
    configured_features,
    feature_section,
    make_runner_config,
    parse_frontmatter_features,
    parse_runner_summary,
    runner_test_list,
    select_bucket_files,
)


class Test262FeatureReportTests(unittest.TestCase):
    def test_set_composition_buckets_cover_each_method(self):
        methods = {
            "difference",
            "intersection",
            "isDisjointFrom",
            "isSubsetOf",
            "isSupersetOf",
            "symmetricDifference",
            "union",
        }
        set_buckets = [bucket for bucket in BUCKETS if bucket.test262_tag == "set-methods"]

        self.assertEqual(
            {bucket.label for bucket in set_buckets},
            {f"Set.prototype.{method}" for method in methods},
        )
        self.assertEqual(
            {path for bucket in set_buckets for path in bucket.paths},
            {f"built-ins/Set/prototype/{method}" for method in methods},
        )

    def test_parse_inline_and_yaml_sequence_features(self):
        inline = "/*---\nfeatures: [Map, upsert]\n---*/\nMap.prototype.getOrInsert"
        sequence = "/*---\nfeatures:\n  - Array.fromAsync\n  - async-functions\n---*/\n"
        self.assertEqual(parse_frontmatter_features(inline), {"Map", "upsert"})
        self.assertEqual(parse_frontmatter_features(sequence), {"Array.fromAsync", "async-functions"})

    def test_reject_unterminated_inline_feature_list(self):
        with self.assertRaisesRegex(ValueError, "unterminated"):
            parse_frontmatter_features("/*---\nfeatures: [upsert\n---*/")

    def test_select_only_tagged_files_and_enforce_bucket_cap(self):
        bucket = FeatureBucket("sample", "sample", "upsert", ("built-ins/Map",))
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            test_dir = root / "test" / "built-ins" / "Map"
            test_dir.mkdir(parents=True)
            (test_dir / "selected.js").write_text("/*---\nfeatures: [upsert]\n---*/\n", encoding="utf-8")
            (test_dir / "other.js").write_text("/*---\nfeatures: [Map]\n---*/\n", encoding="utf-8")
            self.assertEqual(select_bucket_files(root, bucket), ["test/built-ins/Map/selected.js"])
            with self.assertRaisesRegex(ValueError, "cap is 0"):
                select_bucket_files(root, bucket, limit=0)

    def test_extract_only_engine_feature_section(self):
        source = "[config]\nerrorfile=known.txt\n[features]\nupsert\nAsyncDisposableStack=skip\n[exclude]\ntest/known.js\n"
        features = feature_section(source)
        config = make_runner_config(Path("/tmp/harness"), features)
        supported, skipped = configured_features(features)
        self.assertEqual(supported, {"upsert"})
        self.assertEqual(skipped, {"AsyncDisposableStack"})
        self.assertNotIn("errorfile", config)
        self.assertNotIn("[exclude]", config)
        self.assertIn(f"harnessdir={Path('/tmp/harness').resolve()}", config)

    def test_parse_runner_execution_and_skip_summary(self):
        self.assertEqual(parse_runner_summary("noise\nResult: 2/18 errors, 1 skipped\n"), (2, 18, 1))
        self.assertEqual(parse_runner_summary("Result: 0/20 error\n"), (0, 20, 0))
        with self.assertRaisesRegex(ValueError, "did not print"):
            parse_runner_summary("runner crashed")

    def test_runner_list_uses_absolute_paths_outside_test262_root(self):
        root = Path("/tmp/test262")
        entries = runner_test_list(root, ["test/built-ins/Math/sumPrecise/name.js"])
        self.assertTrue(Path(entries[0]).is_absolute())
        self.assertTrue(entries[0].endswith("test/built-ins/Math/sumPrecise/name.js"))


if __name__ == "__main__":
    unittest.main()
