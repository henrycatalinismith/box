# Projects

A project is a [Zellij layout](https://zellij.dev/documentation/layouts) in `~/.config/box/projects`. Press ⌘N and Box lets you pick one to start a new session from, named after the file.

```kdl
layout {
    cwd "~/src/api"
    default_tab_template {
        children
        pane size=1 borderless=true {
            plugin location="compact-bar"
        }
    }
    tab focus=true {
        pane command="opencode" {
            args "busy" "Paginate the sessions endpoint"
        }
    }
    tab {
        pane command="cargo" {
            args "run"
        }
    }
}
```

Panes with `start_suspended true` wait for Enter before running. Start or stop them with **Run or Suspend Commands** in the palette.
