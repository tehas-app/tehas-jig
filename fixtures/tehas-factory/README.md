# Fixture: tehas-factory's fuzz targets

`fuzz/fuzz_targets/` is copied byte for byte from tehas-app/tehas-factory
at 5894257 (Apache-2.0). `fuzz/specs/` holds the specs extracted from
them. The tests copy this folder and `jigs/fuzz-target/` into a scratch
folder, adopt the targets with `tehas-jig apply`, and require each to
come back as the original plus one marker line.
