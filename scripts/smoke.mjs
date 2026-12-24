import assert from "node:assert/strict";

const origin = process.env.SMOKE_ORIGIN ?? "http://127.0.0.1:3000";
const token = process.env.LOCAL_OPERATOR_TOKEN;
assert.ok(token, "Set LOCAL_OPERATOR_TOKEN before running against a fresh development database.");

const png = new Blob(
  [Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAAH3RFWHRDb21tZW50AGkxOG4tb29wcy10ZXN0LW1ldGFkYXRhIHW/HAAAAAxJREFUeJxj+M/AAAADAQEAyf6S7wAAAABJRU5ErkJggg==", "base64")],
  { type: "image/png" },
);
const authorization = { authorization: `Bearer ${token}` };
const graphql = (query, variables, headers = {}) => fetch(`${origin}/api/graphql`, {
  method: "POST", headers: { "content-type": "application/json", ...headers },
  body: JSON.stringify({ query, variables }),
}).then((response) => response.json());

function publish(body, headers = authorization, image = png) {
  const data = new FormData();
  data.append("body", body);
  data.append("language", "en");
  data.append("image", image, "screenshot.png");
  data.append("alt", "First screenshot");
  if (body === "Case 1: a date shown in the wrong format") {
    data.append("image", image, "second.png");
    data.append("alt", "Second screenshot");
  }
  return fetch(`${origin}/api/posts`, { method: "POST", headers, body: data });
}

const query = "query($id: UUID!) { post(id: $id) { body images { id alt width height } } }";
const remove = "mutation($id: UUID!) { deletePost(id: $id) }";
const ids = [];

try {
  assert.equal((await graphql("{ operator }")).data.operator, false);
  assert.equal((await graphql("{ operator }", {}, authorization)).data.operator, true);
  assert.equal((await publish("Anonymous post", {})).status, 403);
  assert.equal((await publish("Invalid image", authorization, new Blob(["not an image"]))).status, 400);
  assert.equal((await publish("👩‍💻".repeat(1001))).status, 400);

  for (let number = 1; number < 20; number += 1) {
    const body = number === 1 ? "Case 1: a date shown in the wrong format" : `Case ${number}`;
    const response = await publish(body);
    assert.equal(response.status, 201, await response.clone().text());
    ids.push((await response.json()).id);
  }

  const results = await Promise.all([publish("Concurrent case A"), publish("Concurrent case B")]);
  assert.deepEqual(results.map((response) => response.status).sort(), [201, 429]);
  for (const result of results) {
    if (result.ok) ids.push((await result.json()).id);
  }

  const [id] = ids;
  const detail = (await graphql(query, { id })).data.post;
  assert.equal(detail.images.length, 2);
  assert.deepEqual(detail.images.map((image) => image.alt), ["First screenshot", "Second screenshot"]);
  assert.deepEqual(detail.images.map((image) => image.width), [1, 1]);

  const imageUrl = `${origin}/api/images/${detail.images[0].id}/full.jpg`;
  const imageResponse = await fetch(imageUrl);
  assert.equal(imageResponse.headers.get("content-type"), "image/jpeg");
  assert.equal(imageResponse.headers.get("cache-control"), "no-store");
  const jpeg = Buffer.from(await imageResponse.arrayBuffer());
  assert.equal(jpeg.readUInt16BE(0), 0xffd8);
  assert.equal(jpeg.includes("i18n-oops-test-metadata"), false);

  const list = "query($after: String) { posts(after: $after) { nextCursor items { id } } }";
  const first = (await graphql(list)).data.posts;
  const second = (await graphql(list, { after: first.nextCursor })).data.posts;
  assert.equal(first.items.length, 12);
  assert.equal(second.items.length, 8);
  assert.equal(new Set([...first.items, ...second.items].map((item) => item.id)).size, 20);

  for (const locale of ["ja", "en"]) {
    const page = await fetch(`${origin}/${locale}/posts/${id}`, { headers: { "user-agent": "Twitterbot/1.0" } });
    assert.equal(page.status, 200);
    const html = await page.text();
    assert.ok(html.includes(`<html lang="${locale}"`));
    const head = html.split("</head>")[0];
    assert.match(head, /property="og:image"/);
    assert.match(head, /name="twitter:card" content="summary_large_image"/);
    assert.ok(html.includes("First screenshot"));
    assert.ok(html.includes("x.com/intent/tweet"));
  }
  assert.equal((await fetch(`${origin}/posts/${id}`, { redirect: "manual" })).status, 308);
  assert.equal((await graphql(remove, { id })).errors[0].message, "forbidden");
  assert.equal((await graphql(remove, { id }, authorization)).data.deletePost, true);
  assert.equal((await graphql(query, { id })).data.post, null);
  assert.equal((await fetch(imageUrl)).status, 404);
  assert.equal((await fetch(`${origin}/en/posts/${id}`)).status, 404);
  assert.equal((await publish("Deleting did not reset the limit")).status, 429);
  console.log("Post publishing, authorization, image delivery, SSR metadata, pagination, quota, and deletion passed.");
} finally {
  for (const id of ids) await graphql(remove, { id }, authorization);
}
