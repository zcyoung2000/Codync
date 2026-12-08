import http from "node:http";

const records = [];
const server = http.createServer((request, response) => {
  const address = new URL(request.url ?? "/", "http://127.0.0.1:18761");
  response.setHeader("Cache-Control", "no-store");
  if (address.pathname === "/stop" && request.method === "POST") {
    response.end("stopping");
    server.close();
    return;
  }
  if (address.pathname === "/records") {
    response.setHeader("Content-Type", "application/json");
    response.end(JSON.stringify(records));
    return;
  }
  records.push({ path: address.pathname, method: request.method, time: Date.now() });
  response.setHeader("Content-Type", "text/html; charset=utf-8");
  if (address.pathname === "/control") {
    response.end('<!doctype html><title>Positive control</title><iframe id="control-frame" src="/positive-nested-case-20261207"></iframe>');
  } else {
    response.end("<!doctype html><title>Fixture request received</title><h1>Loopback fixture only</h1>");
  }
});

server.listen(18761, "127.0.0.1", () => console.log("Artifact observation receiver http://127.0.0.1:18761"));
