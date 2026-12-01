# Make a Cairn example

From a Cairn source checkout with Nix, create a disposable lifecycle and inspect a scaffolded change:

```bash
export CAIRN_SOURCE=$PWD
export REPO=$(mktemp -d)

nix run path:$CAIRN_SOURCE#cairn -- init --root "$REPO"
nix run path:$CAIRN_SOURCE#cairn -- template apply generic-cli --root "$REPO" --execute
nix run path:$CAIRN_SOURCE#cairn -- scaffold change add-friendly-start \
  --root "$REPO" --request-file examples/make-a-cairn/request.md --execute

nix run path:$CAIRN_SOURCE#cairn -- validate --root "$REPO"
nix run path:$CAIRN_SOURCE#cairn -- gate proposal add-friendly-start --root "$REPO"
nix run path:$CAIRN_SOURCE#cairn -- gate design add-friendly-start --root "$REPO"
nix run path:$CAIRN_SOURCE#cairn -- gate tasks add-friendly-start --root "$REPO"
nix run path:$CAIRN_SOURCE#cairn -- readiness add-friendly-start --root "$REPO" --format summary
```

The request becomes four draft artifacts plus the template's quickstart:

```text
.cairn/changes/add-friendly-start/design.md
.cairn/changes/add-friendly-start/proposal.md
.cairn/changes/add-friendly-start/specs/developer-experience/spec.md
.cairn/changes/add-friendly-start/tasks.md
docs/cairn-quickstart.md
```

Scaffolding uses fixed text and matching requirement references. A passing planning gate does not establish implementation or completion. Edit the draft and run real project checks before completing it; see [the tutorial](../../docs/tutorials/make-a-cairn.md).

`init` creates empty lifecycle directories, without `.gitkeep` files. Use `docs-lifecycle` or `rust-nix` instead of `generic-cli` for those onboarding guides.
