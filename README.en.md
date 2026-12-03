# RustDot

[Italiano](README.md)

A personal AI agent that runs on your own computer, with local models or your own subscriptions. You hand it a job
from your phone, by typing or by voice. It works with your accounts and **asks you before it sends, publishes or
changes anything**.

![An email to approve on a computer and a post to approve on a phone](docs/schermate.png)

The yellow slips are the requests waiting for you. They show exactly what will go out, you can correct them, and they
wait even if you close the browser or restart the computer.

The interface is in Italian only for now. This page gives the Italian names of buttons and pages in «quotes».

**Contents:** [what it does](#what-it-does) · [install](#install) · [choosing a model](#choosing-a-model) ·
[tools](#tools) · [skills](#skills) · [automations](#automations) · [voice](#voice) ·
[away from home](#using-it-away-from-home) · [appearance](#making-it-yours) · [security](#security) ·
[troubleshooting](#troubleshooting) · [what has been tested](#what-has-been-tested) · [development](#development)

## What it does

| | On its own | After you confirm |
| --- | --- | --- |
| **Gmail** | Searches and reads | Sends, replies, archives, trashes |
| **Google Calendar** | Reads events | Creates events and invites people |
| **YouTube** | Statistics, videos, comments | Replies to comments, changes titles and descriptions |
| **Instagram** | Profile, posts, comments | Publishes photos, replies to comments |
| **Gokapi** | Lists shared files | Uploads a file and creates its link, deletes it |
| **Figma** | Reads projects and comments, exports images, draws screens | Replies to comments |
| **Web** | Searches and reads pages | |
| **Automations** | Runs them on time | Creates, changes and tries them while talking with you |
| **Other services** | | Any MCP server over HTTP |

Every permission can be changed: always ask, never ask, off.

## Install

Download the file for your system from the [latest release](https://github.com/hexstudio-tech/RustDot/releases/latest)
and open it.

| System | File | The first time |
| --- | --- | --- |
| **macOS** 11 or later, Apple Silicon and Intel | `RustDot-macos.zip` | Open RustDot, then System Settings → Privacy & Security → "Open Anyway" |
| **Windows** 10 and 11 | `rustdot-windows-x86_64.exe` | "More info" → "Run anyway" |
| **Linux** x86_64 | `rustdot-linux-x86_64.tar.gz` | Extract and open `rustdot`. If your file manager does not start it, run `./rustdot` in a terminal |
| **Linux** ARM, such as a 64-bit Raspberry Pi | `rustdot-linux-aarch64.tar.gz` | As above |

macOS and Windows show a warning because the programs are not signed with a paid certificate. GitHub builds the files
from this code.

After the first run, RustDot appears among the apps of Windows and Linux: search for it there to open it again.

### First access

The browser opens the **guided setup**: password, address for outside access, model, tools, other devices. You can
skip any step and come back to it from «Impostazioni» (settings).

**The setup code** is needed only once, to choose the password. It proves that you are at the computer that runs
RustDot: without it, whoever found the address first could choose the password instead of you. If you open RustDot
from the app menu you don't have to type it, because the page already has it.

## Choosing a model

In «Impostazioni» → «Modello» you choose where it runs. You can change it at any time, even halfway through a job.

### On this computer

What you write and the data of your accounts stay at home.

RustDot reads the graphics card, RAM, processor and free space. If it gets them wrong, or the model will run on another
computer, you can correct them. It then suggests three choices (light, balanced, most capable) and tells you whether
each model will be fast, slow or too big. This is an estimate based on memory sizes, not a measurement.

| Program | When to choose it |
| --- | --- |
| **[Ollama](https://ollama.com/download)** | You already have it, or use it with other apps. You install it yourself |
| **[llama.cpp](https://github.com/ggml-org/llama.cpp)** | The suggested choice when starting from nothing: RustDot installs and starts it, and it splits the model between graphics card and RAM |
| **[vLLM](https://github.com/vllm-project/vllm)** | Many requests at once. Linux with NVIDIA only, and the whole model must fit in the graphics card |
| **[AirLLM](https://github.com/lyogavin/airllm)** | Models bigger than your memory, NVIDIA only. It reads them from disk again for every word: a sentence can take minutes |

The engines that RustDot starts come up at the first request and close after 15 minutes, which frees the memory. A
server that is already running is found automatically, or you can give its address.

**Other models.** You can search those of [Unsloth](https://huggingface.co/unsloth), all of Hugging Face or Ollama's
library. For every version you see its size, a verdict and the page with its licence. During the download you see
where it comes from and how much is left. «Interrompi» really stops it; with llama.cpp, starting it again resumes
from where it was.

The model must know how to use tools ("tool calling"): RustDot warns you when it does not. Models with 3 billion
parameters are enough for searches but often get jobs with several steps wrong.

### How much context you need

Context is what the model keeps in mind: the request, the tools, the texts it has read and the answer. It is measured
in tokens, roughly three quarters of a word. When it is full, the oldest messages are forgotten. The bigger it is, the
more memory it takes.

The page tells you which uses each size covers (quick questions, mail and calendar, research and documents, long
jobs), how much memory it costs and which one suits your computer.

### Subscriptions and keys

With an external service, your requests and the data needed to carry them out go through it.

| Service | Subscription | API key, pay as you go |
| --- | --- | --- |
| **OpenAI** | ChatGPT, with the [official sign-in for open-source programs](https://developers.openai.com/siwc/token-sharing-open-source/sign-in) | Yes |
| **Anthropic** | Through [Claude Code](https://code.claude.com/docs/en/setup), if it is installed and signed in | Yes |
| **Kimi** | Through Kimi Code, or with the key of the subscription | Yes |
| **GLM** | Coding Plan key, with the limits below | Yes |
| **Qwen** | Coding Plan key, with the limits below, or Token Plan key | Yes |
| **DeepSeek** | None exists | Yes |
| **OpenCode Go** | With the key of your account | |
| **Google Gemini, OpenRouter** | | Yes |

Each plan has its own rules, which can change:

- The **GLM Coding Plan** is valid [only in supported programs](https://docs.z.ai/devpack/usage-policy), and RustDot
  is not one of them.
- The **Qwen Coding Plan** is valid
  [only in coding tools](https://www.alibabacloud.com/help/en/model-studio/coding-plan), not for automated use.
- **Claude.ai:** Anthropic [does not let other apps](https://code.claude.com/docs/en/legal-and-compliance) offer its
  sign-in. RustDot does not, and never sees your credentials: it starts the program you already have.

Using a plan against its rules can cost you the account. An API key is the safest choice in the long run.

### Fewer tokens

The «Guarda subito» buttons read mail, calendar, comments and files without a model. An automation can start from that
data and call the model only when something is new. The model receives only the tools the request needs. Usage is
shown in «Impostazioni» → «Modello».

## Tools

The «Strumenti» page has three parts: services, skills and permissions. Services are cards with a search box. The
credentials are yours: there is no server of ours in between.

![The tools page and an automation to approve](docs/strumenti.png)

- **Google:** you create an app in your own Google Cloud console. Publish it, or the sign-in expires every 7 days.
- **Instagram:** needs a professional account, a Meta app and outside access.
- **Gokapi:** the address of your server and an API key. Then attach a file and ask to share it for three days.
- **Figma:** a personal token. Figma does not let outside programs create layers, so the screens RustDot draws enter
  your files through a small plugin, included and explained on the page.
- **Ready to add:** Exa, Firecrawl, Context7, DeepWiki, Microsoft Learn and AWS Knowledge without an account; GitHub
  and Stripe with a token.
- **Any other service** with an MCP server reachable over HTTP, with or without a token.

In «Permessi» you decide what it can do on its own. Turn off what you don't use: small models work better with few
choices.

## Skills

A skill tells the model how to do a job well, step by step, so even a small model follows a proven method. 14 are
included:

- **mail and calendar:** summarise the mail, reply to an email, tidy up the mail, prepare the day, make an appointment;
- **research and writing:** in-depth research, compare before buying, summarise a document, write a text;
- **making things:** a bot or an automation, an Instagram post, a Figma screen, a program;
- **comments:** reply to comments.

A skill joins in by itself when the request contains its words, or you choose it with the book button while writing.
The message shows which one was used. In «Strumenti» → «Abilità» you can read, change and turn them off, create new
ones and import a `SKILL.md` file. You can also tell RustDot during a job to save a method as a skill.

The built-in skills and the words that call them are in Italian. An imported skill is text that the model will follow:
read it before saving it.

## Automations

Automations are jobs that start on their own: once, every hour, every day, on certain days of the week, every month.

On the «Automazioni» page, write what should happen and when, for example "every morning at 8 summarise the unread
mail". The assistant asks for what is missing, prepares the instructions and shows you the slip to confirm. You can
also do it from any job. «Cambiala parlando» changes an existing one by talking, and «Prova ora» runs it straight away.
If you prefer, there is a form.

If the computer is off at the scheduled time, the automation runs once when it is back on.

## Voice

In «Impostazioni» → «Voce» you install either part or both. They work on the computer that runs RustDot: your voice goes to no
external service and recordings are deleted straight away.

- **Dictation** (about 460 MB): press the microphone, speak for up to four minutes, then press «Trascrivi». The text
  arrives in the box, where you can correct it before sending. It recognises 25 European languages by itself.
- **Reading aloud** (about 120 MB): ten voices in 31 languages, with adjustable speed. Every answer has an «Ascolta»
  button. Answers can also be read automatically, always or only when you dictated.

On a phone the microphone needs an https address: see below. The models are NVIDIA's
[Parakeet v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) (CC BY 4.0 licence) and
[Supertonic 3](https://huggingface.co/Supertone/supertonic-3), run by
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx).

## Using it away from home

In «Impostazioni» → «Accesso» you choose how to get a fixed address. You do it once: RustDot brings it back at every
start, and you sign in from every device with the same password.

- **You have no domain:** with a free [Tailscale](https://tailscale.com/pricing) account you get an address ending in
  `ts.net`, open to every browser through [Funnel](https://tailscale.com/kb/1223/funnel). On Linux, RustDot uses a copy
  of its own and installs nothing. macOS and Windows need the Tailscale app. Other devices on the same account can also
  reach the programs running on the computer: use an account that only you use.
- **You have a domain on Cloudflare:** sign in, choose the domain and get, for example, `rustdot.yourdomain.com`. For
  extra protection you can turn on
  [Cloudflare Access](https://developers.cloudflare.com/cloudflare-one/policies/access/), leaving the `/media/*` path
  open, because Instagram downloads the photos from there.
- **You just want to try it:** a temporary address needs no account but changes at every start.

On your phone choose "Add to Home Screen" to use it like an app.

**If the computer goes to sleep** it receives nothing, and nobody can wake it from the internet. There are two ways
around this:

- turn on «Non far dormire il computer» in «Impostazioni» → «Sistema»;
- keep RustDot on a small device that is always on, such as a Raspberry Pi, and point it to the model server of the big
  computer. With «Sveglialo quando serve» it wakes that computer over the network (Wake-on-LAN) when a request arrives.

**Notifications.** You turn them on for each device in «Impostazioni» → «Notifiche»: they arrive when a request is
waiting for you, even with RustDot closed. They need a fixed https address and, on iPhone and iPad, the app on the Home
Screen. They go through the services of Google, Apple or Mozilla, but they are sent empty: the device reads the text
from your server.

## Making it yours

Every change shows up on all your devices straight away:

- **Appearance:** seven light and dark themes, every single colour, font, sizes, corners, spacing, background image,
  your own CSS. If a colour makes text unreadable, it tells you.
- **Layout:** menu position, which entries and in what order, blocks on the home page, shortcuts to frequent requests.
- **Assistant:** name, character, standing instructions, maximum number of steps.

You can export the profile from «Sistema» and import it elsewhere. If a change makes the interface unusable, open
`/?base`: it ignores your choices until you fix them.

## Security

The agent reads texts written by others, which can contain hostile instructions. That is why the defences are in the
code and not in the instructions to the model:

- Actions that write ask for confirmation, and the description of the item is read from the service.
- After private data has been read, web addresses composed by the model ask for confirmation.
- Page reading cannot reach your home network.
- Tokens are encrypted with a key kept in a separate file from the database.

«Non chiedere più» (don't ask again) removes the confirmation for that action in every job: avoid it for email.

If you lose a device, change the password in «Impostazioni» → «Accesso»: all the others are signed out.

The data is in a single folder, shown in «Impostazioni» → «Sistema». For a full backup copy all of it: it also contains
the key.

## Troubleshooting

**Forgotten password.** On the computer that runs RustDot:

```bash
# Linux
~/.local/share/rustdot/bin/rustdot reset-password
# macOS
~/Library/"Application Support"/RustDot/bin/rustdot reset-password
# Windows, in PowerShell
& "$env:LOCALAPPDATA\RustDot\bin\rustdot.exe" reset-password
```

**The ChatGPT sign-in stops with an error.** Try again in a private browser window. If it goes on, connect another
way: not every account allows this sign-in.

**RustDot says that llama.cpp is older than the model.** It is using a copy you already had. In «Scarica un altro
modello» choose llama.cpp and press «Installa una copia aggiornata».

**Kimi Code asks you to sign in.** The sign-in expires: run `kimi login` in a terminal.

**The microphone does not start.** Browsers allow it only over https or on the computer that runs RustDot.

**Not enough space.** «Libera spazio» in «Impostazioni» → «Modello» deletes downloaded models.

## What has been tested

RustDot is a **beta**. These are its known limits:

| | Status |
| --- | --- |
| Jobs with llama.cpp and Ollama servers already running, Claude Code, public MCP servers, temporary Cloudflare tunnel | Really tested |
| Searching for models, downloading from Hugging Face with stop and resume | Really tested |
| Interface on computer and phone, light and dark, down to 320 px | Tested in Chromium |
| Creating an automation by talking | Tested from start to end with a simulated model. With a real one it depends on how capable it is |
| llama.cpp installed and started by RustDot | Starting is tested, a whole conversation is not |
| Dictation and reading aloud | The path is tested with simulated programs. Quality and speed are not measured |
| Google, Instagram, Gokapi, Figma, ChatGPT sign-in, fixed addresses, Wake-on-LAN | Only with simulated services |
| Keys for Kimi, GLM, Qwen, DeepSeek and the other services | The addresses answer and refuse a false key. No real key tried |
| Installing vLLM and AirLLM | Not tested |

If you try any of these, [tell us how it went](https://github.com/hexstudio-tech/RustDot/issues).

## Development

You need [Rust](https://rustup.rs), Node 22.18 or later and a C compiler. On Linux, `scripts/install.sh` builds RustDot
and starts it as a service.

```bash
(cd web && npm install && npm run build)
cargo run                 # server on 127.0.0.1:7777
cd web && npm run dev     # interface with automatic reload
cargo test                # uses simulated services, no model needed
(cd web && npm test)      # calculations of the interface
```

Decisions, structure and open work are in the [plan](docs/PIANO.md), in Italian.

## Licence

[MIT](LICENSE)

RustDot is an independent project written in Rust. It is not affiliated with the Rust project or the Rust Foundation.
