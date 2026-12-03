"""Serves a model through AirLLM with the chat API that RustDot speaks, one answer at a time.

AirLLM has no server of its own. RustDot starts this file in the environment it prepared for it."""
import hmac
import json
import os
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from airllm import AutoModel
from transformers import StoppingCriteria, StoppingCriteriaList, TextIteratorStreamer

NAME, KEY = os.environ["RUSTDOT_NAME"], os.environ["RUSTDOT_KEY"]
print("Preparo il modello: la prima volta lo divide in strati sul disco", flush=True)
model = AutoModel.from_pretrained(os.environ["RUSTDOT_MODEL"], compression="4bit")
busy = threading.Lock()


class Gone(StoppingCriteria):
    """Ends the generation when nobody is reading any more: a word can take seconds."""

    def __init__(self):
        self.yes = False

    def __call__(self, input_ids, scores, **kwargs):
        return self.yes


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def answer(self, status, body):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        self.answer(200, {"status": "ok"})

    def do_POST(self):
        if not hmac.compare_digest(self.headers.get("authorization", "").encode(), f"Bearer {KEY}".encode()):
            return self.answer(401, {"error": {"message": "chiave errata"}})
        body = json.loads(self.rfile.read(int(self.headers["content-length"])))
        with busy:
            try:
                self.generate(body)
            except (BrokenPipeError, ConnectionResetError):
                pass

    def event(self, body):
        self.wfile.write(f"data: {json.dumps(body)}\n\n".encode())
        self.wfile.flush()

    def generate(self, body):
        tokenizer = model.tokenizer
        # templates ignore the options that they do not know
        inputs = tokenizer.apply_chat_template(
            body["messages"], add_generation_prompt=True, return_tensors="pt", return_dict=True, enable_thinking=False
        )
        count = inputs["input_ids"].shape[1]
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        streamer, gone, problem = TextIteratorStreamer(tokenizer, skip_prompt=True, skip_special_tokens=True), Gone(), []

        def work():
            try:
                model.generate(
                    inputs["input_ids"].to(model.device),
                    attention_mask=inputs["attention_mask"].to(model.device),
                    max_new_tokens=body.get("max_tokens", 512),
                    use_cache=True,
                    streamer=streamer,
                    stopping_criteria=StoppingCriteriaList([gone]),
                )
            except Exception as error:
                problem.append(str(error) or type(error).__name__)
                streamer.end()

        worker = threading.Thread(target=work)
        worker.start()
        written = 0
        try:
            for text in streamer:
                written += 1
                self.event({"choices": [{"delta": {"content": text}}]})
        finally:
            gone.yes = True
            worker.join()
        if problem:
            self.event({"error": {"message": problem[0]}})
        self.event({"choices": [], "usage": {"prompt_tokens": count, "completion_tokens": written}})
        self.wfile.write(b"data: [DONE]\n\n")


print("Pronto", flush=True)
ThreadingHTTPServer(("127.0.0.1", int(os.environ["RUSTDOT_PORT"])), Handler).serve_forever()
