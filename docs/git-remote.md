# Git remote configuration

Cairn's canonical SSH remote is:

```text
git@github.com:OnixResearch/cairn.git
```

For SSH access, use this spelling for fetch and push:

```bash
git remote set-url origin git@github.com:OnixResearch/cairn.git
git remote set-url --push origin git@github.com:OnixResearch/cairn.git
git remote -v
```

For HTTPS access, use `https://github.com/OnixResearch/cairn.git` instead.

r[verify developer_experience.git_remote_relocation_cleanup.configure]
r[verify developer_experience.git_remote_relocation_cleanup.verify]
r[verify developer_experience.git_remote_relocation_cleanup.docs]
r[verify developer_experience.git_remote_relocation_cleanup.validation]
