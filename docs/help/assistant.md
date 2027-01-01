# The assistant

<!-- help
menu/tools/Assistant/Ask the assistant
panel/assistant
-->

The assistant answers questions about your project and can change it. Open it with `Alt+A`, or with its tab on the
right.

For example: *What does this circuit do?* or *Add a power LED to the 5 V net.*

Changes come as a [proposal](placing-routing.md#accept-or-reject). You see them in the drawing and accept or reject
them. An accepted proposal can be undone.

It makes mistakes. Check values and part numbers yourself, and compare with the datasheet.

## Choose a service

<!-- help
menu/tools/Assistant/Service and model…
dialog/assistant-setup
-->

The assistant needs a language model. You choose it under **Tools ▸ Service and model…**:

* a service on the internet, such as Anthropic, OpenAI or OpenRouter, with your own account and key, which charges
  you for what you use; OpenAI works in the desktop app only,
* or a program on your own computer, such as Ollama or LM Studio. Give the model at least 32,000 tokens of room.

The window says what is sent and where to. Nothing is sent before you agree and ask something. Then your words go out
with what the assistant reads of your project to answer. There is no Electura server in between.

The desktop app keeps your key in the key store of your computer. In a browser it is gone when you reload the page.

## Use another agent

A program that works with a language model, such as Claude Code, can read, check and change a project file through the
server `electura-mcp`. How to set it up is in the
[README](https://github.com/bbonsen/Electura#connect-an-agent).

Save the project in Electura first, and open it again when the agent is done: the app does not notice that the file
changed.
