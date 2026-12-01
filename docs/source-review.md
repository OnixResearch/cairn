# Detached source-review evidence

`cairn source-review` prepares signing bytes, assembles externally signed reviews,
and independently verifies `cairn.source-review-attachment.v1` attachments. Cairn
does not generate keys, sign, or invent an approval.

Supply an explicit reviewed claim and verification policy. The policy owns public
keys, currentness observations, generations, revocations, and the approval
threshold. Each signed claim binds the `mantle-release-source` v1 projection,
claim root, and review-policy digest.

## Sign and verify

Set `EVIDENCE` to the directory containing `claim.json` and
`verification-policy.json`; set the reviewer identity, key label, generation, and
public key to the values admitted by that policy. Run the commands from that
directory so redirected output stays beside the inputs:

```bash
cd "$EVIDENCE"
cairn source-review signing-request --root . \
  --claim claim.json --policy verification-policy.json \
  --producer "$REVIEWER" --key-id "$KEY_LABEL" --generation "$GENERATION" \
  --public-key-hex "$PUBLIC_KEY_HEX" > request.json
cairn source-review signing-request --root . \
  --claim claim.json --policy verification-policy.json \
  --producer "$REVIEWER" --key-id "$KEY_LABEL" --generation "$GENERATION" \
  --public-key-hex "$PUBLIC_KEY_HEX" --raw > unsigned-statement.bin
```

Use an external signer to sign the exact `unsigned-statement.bin` bytes, then
supply the detached signature as hex:

```bash
cairn source-review assemble --root . \
  --request request.json --policy verification-policy.json \
  --signature-hex "$DETACHED_SIGNATURE_HEX" > attachment.json
cairn source-review verify --root . \
  --attachment attachment.json --policy verification-policy.json
```

The JSON request also carries the unsigned bytes as `canonical_statement_hex`.
Repeated `--include signed-row.json` arguments add separately signed review rows.

## Admission rules

File arguments are relative to `--root`, capability-confined, and limited to
1 MiB per read. Inputs reject unknown or duplicate fields, unsupported schemas,
malformed lowercase hex, and incorrect non-claims. Bounds admit at most 64
reviews, trusted keys, and author-key hashes.

Approval counts distinct full keys, not display names. Duplicate full keys are
rejected; author keys are excluded when policy requires it. Review keys must be
authorized exclusively for `source-review-approval`, with currentness references
matching the signed verifier context.

`assemble` can emit an insufficient attachment, including a signed
`needs_revision`. `verify` exits nonzero for invalid or insufficient evidence
until approved keys meet the nonzero threshold.

Logical subject, claim, and attachment identities use BLAKE3 over their schema
domain, NUL, and recursively key-sorted compact JSON. Exact input-file bytes have
a separate artifact identity. Attachment rows normalize by full key digest and
Artifact Auth statement identity.

Every claim, policy, and attachment carries seven fixed non-claims: review does
not prove source correctness, review quality, build correctness, reproducibility,
witness independence, deployment safety, or release eligibility. These reviews
are not build witnesses or release signatures; consumers must verify signatures
independently.
