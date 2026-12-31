# Test Fixtures

Hand-authored XMP fixtures for canonical-rights-metadata tests.

## Provenance

The canonical-rights tests construct 1x1 RGB PNGs in memory in
`tests/canonical_rights.rs` and embed hand-written XMP payloads as raw iTXt
chunks. These fixtures are not produced by the `stegoeggo` writer and are not
stored as image files here.

The conformance fixture set lives in `conformance/`; see
`conformance/README.md` for its generators and provenance, including both
`stegoeggo`-generated and independent fixtures.

The XMP payloads follow the W3C RDF/XMP specification and use:

- PLUS namespace: `http://ns.useplus.org/ldf/xmp/1.0/`
- Controlled-vocabulary keys from the PLUS LDF standard
- Legacy IPTC DMI properties for backward-compatibility testing

## Fixture scenarios

| Scenario | XMP property form | Notes |
|---|---|---|
| Canonical attribute | `plus:DataMining="http://ns.useplus.org/ldf/vocab/DMI-..."` | Standard attribute on rdf:Description |
| Canonical element | `<plus:DataMining>http://ns.useplus.org/ldf/vocab/DMI-...</plus:DataMining>` | Element child of rdf:Description |
| Alternate prefix | `myplus:DataMining="http://ns.useplus.org/ldf/vocab/DMI-..."` | Arbitrary prefix bound to PLUS namespace |
| Legacy IPTC | `Iptc4xmpExt:DMI-Prohibited="ProhibitedAiMlTraining"` | Legacy StegoEggo DMI property |
| Legacy bare key | `plus:DataMining="DMI-PROHIBITED-AIMLTRAINING"` | Legacy bare value form (still parsed) |
| Agreeing | Both canonical + legacy with same value | No conflict expected |
| Conflicting | Canonical + legacy with different values | Conflict expected |
| Unknown vocab | `plus:DataMining="http://ns.useplus.org/ldf/vocab/DMI-UNKNOWN-VALUE"` | Unrecognized URI |
| Malformed | Broken XML | Parser must not panic |
| No metadata | Plain PNG, no XMP | Empty result expected |

## Why hand-authored?

Keeping the XMP hand-authored avoids closed-loop testing where the writer and
parser share the same internal representation.
