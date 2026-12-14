# Remote sessions

Box can start sessions on other machines over SSH.

Click the console icon at the bottom right of the sidebar and type the machine's address:

```
ssh://user@example.com
```

Box then lists the sessions already running there. Pick **New Session** at the top to start a new one, or pick a running session to attach to it. Either way it appears in the sidebar, named after the machine, like `user@example.com:mellow-otter`. Box only shows the sessions you start or attach to this way, not any others running on the machine.

Quitting Box leaves these sessions running. When Box starts again it shows them in the sidebar once the machine lists them. Closing one from the sidebar ends it on the machine.

The other machine needs:

- Zellij 0.46 or later
- Passwordless login (no password prompt support yet in Box)

Box copies its Zellij config, theme and plugin to `~/.local/share/box/zellij`, and keeps them up to date when you change them, for example by switching theme. Box approves the plugin's permissions in Zellij's cache there, so Zellij doesn't ask for them.

Sessions that Box starts on the machine look and behave like local ones.
