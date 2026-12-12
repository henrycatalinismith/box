# Remote sessions

Box can start sessions on other machines over SSH.

Click the console icon at the bottom right of the sidebar and type the machine's address:

```
ssh://user@example.com
```

Box starts a new session there and switches to it. It appears in the sidebar, named after the machine, like `user@example.com:mellow-otter`. Box only shows the sessions it starts this way, not any others running on the machine.

Quitting Box ends these sessions and everything running in them.

The other machine needs:

- Zellij 0.46 or later
- Passwordless login (no password prompt support yet in Box)

Box copies its Zellij config, theme and plugin to `~/.local/share/box/zellij`, and keeps them up to date when you change them, for example by switching theme. Box approves the plugin's permissions in Zellij's cache there, so Zellij doesn't ask for them.

Sessions that Box starts on the machine look and behave like local ones.
