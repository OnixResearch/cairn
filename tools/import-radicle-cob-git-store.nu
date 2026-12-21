#!/usr/bin/env nu

# Import only the pinned, independently committed mechanism source; no remote is assumed.
const REVISION = "af38dae7e0454b1206512794420a3076ea5a8d1f"
const EXPECTED_BLAKE3 = "ff1392cab83cb76123c56b0a70ab50fa0893788f5a876e4daf614003905a38e0"
const PACKAGE_FILES = [
    "Cargo.toml"
    "src/lib.rs"
    "LICENSE-MIT"
    "LICENSE-APACHE"
]

def snapshot-entries [dir: path] {
    glob $"($dir)/**/*"
    | where { ($in | path type) == "file" }
    | each { |file|
        let rel = ($file | path relative-to $dir)
        { path: $rel, bytes: (open --raw $file) }
    }
    | sort-by path
}

def main [
    source_git: path # Path to the local source Git repository containing the pinned commit
] {
    let script_dir = ($env.FILE_PWD? | default (pwd))
    let root = (git -C ($script_dir | path join "..") rev-parse --show-toplevel | str trim)
    let tmp = (mktemp -d)
    let staged = ($root | path join "vendor" $".cob-import-(random chars --length 8)")
    let destination = ($root | path join "vendor" "radicle-cob-git-store")

    try {
        git -C $source_git cat-file -e $"($REVISION)^{commit}"
        let archive = ($tmp | path join "source.tar")
        git -C $source_git archive --format=tar $REVISION | save --raw --force $archive

        let observed = (b3sum $archive | str trim | split row " " | first)
        if $observed != $EXPECTED_BLAKE3 {
            error make {
                msg: $"COB source archive digest mismatch: expected ($EXPECTED_BLAKE3), observed ($observed)"
            }
        }

        tar -xf $archive -C $tmp
        mkdir ($staged | path join "src")
        for rel in $PACKAGE_FILES {
            cp ($tmp | path join $rel) ($staged | path join $rel)
        }

        if ($destination | path exists) {
            if (snapshot-entries $staged) == (snapshot-entries $destination) {
                print $"Already imported ($REVISION) (archive BLAKE3 ($EXPECTED_BLAKE3))"
                rm -rf $tmp $staged
                return
            }
            error make {
                msg: $"Existing vendor snapshot differs; refusing to overwrite ($destination)"
            }
        }

        mv $staged $destination
        rm -rf $tmp
        print $"Imported ($REVISION) (archive BLAKE3 ($EXPECTED_BLAKE3))"
    } catch { |err|
        if ($tmp | path exists) { rm -rf $tmp }
        if ($staged | path exists) { rm -rf $staged }
        print --stderr $err.msg
        exit 1
    }
}
