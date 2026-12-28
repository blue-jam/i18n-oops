import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const origin = process.env.SMOKE_ORIGIN ?? "http://127.0.0.1:3000";
const apiOrigin = process.env.API_ORIGIN ?? "http://127.0.0.1:4000";
const member = process.env.LOCAL_TEST_MEMBER_TOKEN;
const other = process.env.LOCAL_TEST_OTHER_TOKEN;
const admin = process.env.LOCAL_TEST_ADMIN_TOKEN;
assert.ok(member && other && admin && process.env.DATABASE_URL, "Set the test tokens and DATABASE_URL for a fresh test database.");

function sql(statement) {
  return execFileSync(process.env.SMOKE_PSQL ?? "psql", [
    "-X", "-A", "-t", "-v", "ON_ERROR_STOP=1", "--dbname", process.env.DATABASE_URL, "-c", statement,
  ], { encoding: "utf8" }).trim();
}

sql(`INSERT INTO identities (firebase_uid, kind, enabled) VALUES ('local-test-admin', 'admin', true);
     INSERT INTO daily_posts (owner_uid, day, count)
     VALUES ('local-test-member', (now() AT TIME ZONE 'UTC')::date - 1, 20)`);

const png = new Blob(
  [Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAAH3RFWHRDb21tZW50AGkxOG4tb29wcy10ZXN0LW1ldGFkYXRhIHW/HAAAAAxJREFUeJxj+M/AAAADAQEAyf6S7wAAAABJRU5ErkJggg==", "base64")],
  { type: "image/png" },
);
const bearer = (token) => ({ authorization: `Bearer ${token}` });
const authorization = bearer(member);
const otherAuthorization = bearer(other);
const adminAuthorization = bearer(admin);
const forbidden = (result) => assert.equal(result.errors?.[0].message, "forbidden");
const graphql = (query, variables, headers = {}) => fetch(`${origin}/api/graphql`, {
  method: "POST", headers: { "content-type": "application/json", ...headers },
  body: JSON.stringify({ query, variables }),
}).then((response) => response.json());

function publish(body, headers = authorization, image = png, tags = []) {
  const data = new FormData();
  data.append("body", body);
  data.append("language", "en");
  for (const tag of tags) data.append("tag", tag);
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
  const documented = readFileSync(new URL("../docs/implementation/api-properties.md", import.meta.url), "utf8");
  const schemaFields = await graphql("{ __schema { queryType { fields { name } } mutationType { fields { name } } } }");
  const documentedOperations = [...documented.matchAll(/^\| `([a-z][A-Za-z]*)` \|/gm)].map((item) => item[1]).sort();
  const actualOperations = Object.values(schemaFields.data.__schema)
    .flatMap((type) => type.fields.map(({ name }) => name)).sort();
  assert.deepEqual(documentedOperations, actualOperations, "Every GraphQL operation has a reviewable property entry.");

  const health = await fetch(`${apiOrigin}/health`);
  assert.equal(health.status, 204);
  assert.equal(await health.text(), "");
  assert.equal((await fetch(`${origin}/api/health`)).status, 404);
  const expensiveQuery = `{ ${[0, 1, 2].map((index) => `tags${index}: tags { id }`).join(" ")} }`;
  assert.ok((await graphql(expensiveQuery)).errors?.length);
  const popularList = "posts(popular: true) { nextCursor }";
  const fields = (count) => Array.from({ length: count }, (_, index) => `f${index}: __typename`).join(" ");
  assert.equal((await graphql(`{ ${popularList} ${fields(4)} }`)).errors, undefined);
  for (const broad of [
    `{ ${fields(6)} }`,
    `{ a: ${popularList} b: ${popularList} }`,
    `{ a: ${popularList} ... on Query { b: ${popularList} } }`,
    `{ ...F ...F } fragment F on Query { ${popularList} }`,
    `mutation { ${Array.from({ length: 6 }, (_, index) => `m${index}: __typename`).join(" ")} }`,
  ]) {
    assert.equal((await graphql(broad)).errors?.[0].message, "query_too_broad", broad);
  }
  assert.ok((await graphql("{ ...F } fragment F on Query { ...F }")).errors?.length);
  const oversizedGraphQL = await fetch(`${origin}/api/graphql`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ query: "{ account { status } }" + " ".repeat(128 * 1024) }),
  });
  assert.equal(oversizedGraphQL.status, 413);

  const access = "{ account { status profile { userId displayName } defaultLanguage } }";
  const register = "mutation($id:String!,$name:String!){register(userId:$id,displayName:$name){userId displayName}}";
  const details = { id: "MiXeD_ID", name: "Writer" };
  assert.equal((await graphql(access)).data.account, null);
  assert.equal((await graphql(access, {}, authorization)).data.account.status, "UNREGISTERED");
  assert.deepEqual((await graphql(access, {}, adminAuthorization)).data.account,
    { status: "ADMIN", profile: null, defaultLanguage: null });
  forbidden(await graphql(register, details));
  assert.equal((await graphql(register, { id: "ADMIN", name: "Reserved" }, authorization)).errors[0].message, "invalid_user_id");
  assert.equal((await graphql(register, { id: "名_前", name: "Invalid ID" }, authorization)).errors[0].message, "invalid_user_id");
  // Controls, line breaks and bidirectional controls disguise names; invisible names look empty.
  for (const name of ["Line\nbreak", "Tab\tbed", "\u202Eretirw", "Isolated\u2067", "Marked\u200F", "\u200B\u2060", "\u3164"]) {
    assert.equal((await graphql(register, { id: "disguised", name }, authorization)).errors[0].message, "invalid_display_name", JSON.stringify(name));
  }
  forbidden(await graphql(register, details, adminAuthorization));
  assert.equal((await publish("Before registration")).status, 403);
  assert.equal((await publish("Admin post", adminAuthorization)).status, 403);

  const registrations = await Promise.all([
    graphql(register, details, authorization),
    graphql(register, { id: "mixed_id", name: "Another writer" }, otherAuthorization),
  ]);
  const registered = registrations.findIndex((result) => result.data?.register);
  assert.ok(registered >= 0);
  assert.equal(registrations[registered].data.register.userId, "mixed_id");
  assert.equal(registrations[1 - registered].errors[0].message, "user_id_taken");
  const remainingHeaders = registered === 0 ? otherAuthorization : authorization;
  const remainingId = registered === 0 ? "second-user" : "first-user";
  assert.equal((await graphql(register, { id: remainingId, name: "Another writer" }, remainingHeaders)).data.register.userId, remainingId);
  const ownerId = registered === 0 ? "mixed_id" : "first-user";
  const settings = await graphql('mutation { updateProfile(displayName: "Updated writer", defaultLanguage: "ja") { displayName } }', {}, authorization);
  assert.equal(settings.data.updateProfile.displayName, "Updated writer");
  assert.equal((await graphql('mutation { updateProfile(displayName: "Admin\\u202E") { displayName } }', {}, authorization)).errors[0].message, "invalid_display_name");
  const joined = 'mutation($name:String!){updateProfile(displayName:$name,defaultLanguage:"ja"){displayName}}';
  assert.equal((await graphql(joined, { name: "👩‍💻" }, authorization)).data.updateProfile.displayName, "👩‍💻");
  assert.equal((await graphql(joined, { name: "Updated writer" }, authorization)).data.updateProfile.displayName, "Updated writer");
  assert.equal((await graphql(access, {}, authorization)).data.account.defaultLanguage, "ja");
  const profileRead = "query($id:String!){profile(userId:$id){userId displayName}}";
  const caseInsensitive = await graphql(profileRead, { id: ownerId.toUpperCase() });
  assert.deepEqual(caseInsensitive.data.profile, { userId: ownerId, displayName: "Updated writer" });
  assert.equal((await graphql(profileRead, { id: "_no" })).data.profile, null);
  const update = 'mutation($language:String){updateProfile(displayName:"Updated writer", defaultLanguage:$language){userId}}';
  forbidden(await graphql(update, { language: null }, adminAuthorization));
  assert.equal((await graphql(update, { language: "fr" }, authorization)).errors[0].message, "invalid_language");
  assert.equal((await graphql(access, {}, authorization)).data.account.defaultLanguage, "ja");
  assert.equal((await graphql(update, { language: null }, authorization)).data.updateProfile.userId, ownerId);
  assert.equal((await graphql(access, {}, authorization)).data.account.defaultLanguage, null);
  const adminRead = "{ reports { id } }";
  forbidden(await graphql(adminRead, {}, authorization));
  assert.deepEqual((await graphql(adminRead, {}, adminAuthorization)).data.reports, []);

  const [{ id: firstTag }, { id: secondTag }] = (await graphql("{ tags { id } }")).data.tags;
  const badTag = "00000000-0000-4000-8000-000000000001";
  assert.equal((await publish("Unknown tag", authorization, png, [badTag])).status, 400);
  assert.equal((await publish("Anonymous post", {})).status, 403);
  assert.equal((await publish("Invalid image", authorization, new Blob(["not an image"]))).status, 400);
  assert.equal((await publish("👩‍💻".repeat(1001))).status, 400);

  for (let number = 1; number < 20; number += 1) {
    const body = number === 1 ? "Case 1: a date shown in the wrong format" : `Case ${number}`;
    const response = await publish(body, authorization, png, number === 1 ? [firstTag] : []);
    assert.equal(response.status, 201, await response.clone().text());
    ids.push((await response.json()).id);
  }

  const results = await Promise.all([publish("Concurrent case A"), publish("Concurrent case B")]);
  // The second upload finds the first still running, or the last slot already taken.
  const statuses = results.map((response) => response.status).sort();
  assert.equal(statuses[0], 201);
  assert.ok([429, 503].includes(statuses[1]), `${statuses[1]}`);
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
  assert.equal(imageResponse.headers.get("x-content-type-options"), "nosniff");
  assert.equal((await fetch(imageUrl.replace("full.jpg", "thumb.jpg"))).headers.get("content-type"), "image/jpeg");
  assert.equal((await fetch(imageUrl.replace("full.jpg", "other.jpg"))).status, 404);

  // Put two posts at the same time across the page boundary.
  const tiedIds = ids.slice(7, 9).sort().reverse();
  for (const [index, postId] of ids.entries()) {
    const second = index === 8 ? 7 : index;
    sql(`UPDATE posts SET created_at = '2020-01-01 00:00:00+00'::timestamptz
         + interval '1 second' * ${second} WHERE id = '${postId}'`);
  }
  const otherPost = await publish("Another author's timeline post", otherAuthorization);
  assert.equal(otherPost.status, 201);
  const timelineOtherId = (await otherPost.json()).id;
  const ownerOrder = [...ids.slice(9).reverse(), ...tiedIds, ...ids.slice(0, 7).reverse()];
  // Move the other author's post to the end of the home timeline so the
  // timestamp tie crosses the boundary on both timelines.
  sql(`UPDATE posts SET created_at = '2019-01-01 00:00:00+00' WHERE id = '${timelineOtherId}'`);

  const list = `query($after: String, $author: String) {
    posts(after: $after, author: $author) { nextCursor items { id } }
  }`;
  for (const [author, expected] of [[null, [...ownerOrder, timelineOtherId]], [ownerId.toUpperCase(), ownerOrder]]) {
    const first = (await graphql(list, { author })).data.posts;
    assert.deepEqual(first.items.map((item) => item.id), expected.slice(0, 12));
    assert.ok(first.nextCursor);
    const second = (await graphql(list, { author, after: first.nextCursor })).data.posts;
    assert.deepEqual(second.items.map((item) => item.id), expected.slice(12));
    assert.equal(second.nextCursor, null);

    for (const locale of ["ja", "en"]) {
      const path = author ? `/${locale}/users/${ownerId}` : `/${locale}`;
      for (const [suffix, page] of [
        ["", expected.slice(0, 12)],
        [`?after=${encodeURIComponent(first.nextCursor)}`, expected.slice(12)],
      ]) {
        const response = await fetch(`${origin}${path}${suffix}`);
        assert.equal(response.status, 200);
        const html = await response.text();
        const cards = [...html.matchAll(/<article class="card"><a href="[^"]*\/posts\/([^"]+)"/g)];
        assert.deepEqual(cards.map((card) => card[1]), page);
      }
    }
  }
  assert.equal((await graphql(list, { after: "bad-cursor" })).errors[0].message, "invalid_cursor");
  assert.deepEqual((await graphql(list, { author: "missing-user" })).data.posts.items, []);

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
  forbidden(await graphql(remove, { id }));
  forbidden(await graphql(remove, { id }, adminAuthorization));
  assert.equal((await graphql(remove, { id }, otherAuthorization)).data.deletePost, false);
  const tagged = await graphql("query($id:UUID!){post(id:$id){author{userId} tags{id}}}", { id });
  assert.equal(tagged.data.post.author.userId, ownerId);
  assert.deepEqual(tagged.data.post.tags, [{ id: firstTag }]);
  const editTags = "mutation($id:UUID!,$tags:[UUID!]!){setPostTags(id:$id,tags:$tags)}";
  const readTags = "query($id:UUID!){post(id:$id){tags{id}}}";
  forbidden(await graphql(editTags, { id, tags: [] }));
  forbidden(await graphql(editTags, { id, tags: [] }, adminAuthorization));
  assert.equal((await graphql(editTags, { id, tags: [] }, otherAuthorization)).data.setPostTags, false);
  assert.equal((await graphql(editTags, { id, tags: [badTag] }, authorization)).errors[0].message, "invalid_tags");
  assert.deepEqual((await graphql(readTags, { id })).data.post.tags, [{ id: firstTag }]);
  assert.equal((await graphql(editTags, { id, tags: [] }, authorization)).data.setPostTags, true);
  assert.deepEqual((await graphql(readTags, { id })).data.post.tags, []);
  assert.equal((await graphql(editTags, { id, tags: [firstTag] }, authorization)).data.setPostTags, true);
  const profilePage = await fetch(`${origin}/en/users/${ownerId}`);
  assert.equal(profilePage.status, 200);
  assert.ok((await profilePage.text()).includes("Updated writer"));
  assert.equal((await fetch(`${origin}/users/${ownerId}`, { redirect: "manual" })).status, 308);
  assert.equal((await fetch(`${origin}/admin`, { redirect: "manual" })).status, 308);
  assert.match(await (await fetch(`${origin}/ja/admin`)).text(), /管理ログイン/);

  const hide = "mutation($id: UUID!) { hidePost(id: $id) }";
  forbidden(await graphql(hide, { id }, otherAuthorization));
  const report = 'mutation($id: UUID!){ reportPost(id:$id, reason:"Review requested") }';
  forbidden(await graphql(report, { id }));
  assert.equal((await graphql(report, { id }, otherAuthorization)).data.reportPost, true);
  assert.equal((await graphql(report, { id }, otherAuthorization)).data.reportPost, true);
  assert.equal((await graphql(adminRead, {}, adminAuthorization)).data.reports.length, 1);
  const duplicatePost = ids[1];
  assert.equal((await graphql(report, { id: duplicatePost }, otherAuthorization)).data.reportPost, true);
  const reportList = "{ reports { id postId } }";
  const dismissId = (await graphql(reportList, {}, adminAuthorization)).data.reports.find((item) => item.postId === duplicatePost).id;
  const dismiss = "mutation($id:UUID!){dismissReport(id:$id)}";
  // A repeated report uses no slot, and a new one is refused once today's are used.
  sql("UPDATE site_settings SET daily_report_limit = 2");
  assert.equal((await graphql(report, { id: duplicatePost }, otherAuthorization)).data.reportPost, true);
  assert.equal((await graphql(report, { id: ids[2] }, otherAuthorization)).errors[0].message, "report_daily_limit");
  assert.equal(sql("SELECT count FROM daily_reports WHERE member_uid = 'local-test-other'"), "2");
  sql("UPDATE site_settings SET daily_report_limit = 10");
  forbidden(await graphql(dismiss, { id: dismissId }, authorization));
  assert.equal((await graphql(dismiss, { id: dismissId }, adminAuthorization)).data.dismissReport, true);
  assert.equal((await graphql(dismiss, { id: dismissId }, adminAuthorization)).data.dismissReport, false);
  assert.ok((await graphql(query, { id: duplicatePost })).data.post);
  assert.equal(sql("SELECT count(*) FROM moderation_actions WHERE action = 'dismiss_report'"), "1");

  sql("UPDATE identities SET enabled = false WHERE firebase_uid = 'local-test-admin'");
  forbidden(await graphql(adminRead, {}, adminAuthorization));
  assert.deepEqual((await graphql(access, {}, adminAuthorization)).data.account,
    { status: "RESTRICTED", profile: null, defaultLanguage: null });
  forbidden(await graphql(hide, { id }, adminAuthorization));
  forbidden(await graphql(register, details, adminAuthorization));
  forbidden(await graphql(remove, { id }, adminAuthorization));
  assert.equal((await publish("Revoked admin post", adminAuthorization)).status, 403);
  sql("UPDATE identities SET enabled = true WHERE firebase_uid = 'local-test-admin'");

  const send = "mutation($email:String!){sendInquiry(replyTo:$email,body:\"Please review this post\")}";
  assert.equal((await graphql(send, { email: "invalid@example" })).errors[0].message, "invalid_inquiry");
  const contact = await graphql(send, { email: "contact@example.com" });
  assert.equal(contact.data.sendInquiry, true);
  const inquiries = "{ inquiries { id replyTo } }";
  forbidden(await graphql(inquiries, {}, authorization));
  const inquiry = (await graphql(inquiries, {}, adminAuthorization)).data.inquiries[0];
  assert.equal(inquiry.replyTo, "contact@example.com");
  const close = "mutation($id:UUID!){closeInquiry(id:$id)}";
  forbidden(await graphql(close, { id: inquiry.id }, authorization));
  assert.equal((await graphql(close, { id: inquiry.id }, adminAuthorization)).data.closeInquiry, true);
  assert.equal((await graphql(close, { id: inquiry.id }, adminAuthorization)).data.closeInquiry, false);
  assert.deepEqual((await graphql(inquiries, {}, adminAuthorization)).data.inquiries, []);
  const stored = () => Number(sql("SELECT count(*) FROM inquiries"));
  const beforeAliases = stored();
  const aliases = await graphql('mutation{a:sendInquiry(replyTo:"a@example.com",body:"One") b:sendInquiry(replyTo:"b@example.com",body:"Two")}');
  assert.equal(aliases.errors[0].message, "inquiry_limit");
  assert.equal(stored(), beforeAliases + 1);
  const fromSource = (email, address) => fetch(`${apiOrigin}/graphql`, {
    method: "POST", headers: { "content-type": "application/json", "x-client-ip": address },
    body: JSON.stringify({ query: send, variables: { email } }),
  }).then((response) => response.json());
  // A rejected inquiry returns its slot, so five valid ones still fit.
  assert.equal((await fromSource("invalid@example", "2001:db8::1")).errors[0].message, "invalid_inquiry");
  for (let number = 1; number <= 5; number += 1) {
    assert.equal((await fromSource("source@example.com", `2001:db8::${number}`)).data.sendInquiry, true);
  }
  // Another /64 of the same /48 is the same source.
  for (const address of ["2001:db8::6", "[2001:db8::7]", "[2001:db8::8]:443", "2001:db8:0:ffff::1"]) {
    assert.equal((await fromSource("source@example.com", address)).errors[0].message, "inquiry_limit");
  }
  for (let number = 1; number <= 5; number += 1) {
    assert.equal((await fromSource("port@example.com", `198.51.100.7:${50000 + number}`)).data.sendInquiry, true);
  }
  assert.equal((await fromSource("port@example.com", "198.51.100.7")).errors[0].message, "inquiry_limit");
  assert.equal((await fromSource("source@example.com", "192.0.2.1")).data.sendInquiry, true);
  sql(`INSERT INTO inquiries (reply_to, body) SELECT 'quota@example.com', 'Test' FROM generate_series(1,${59 - stored()})`);
  const intake = await Promise.all([graphql(send, { email: "one@example.com" }), graphql(send, { email: "two@example.com" })]);
  assert.deepEqual(intake.map((item) => item.data?.sendInquiry === true ? "accepted" : item.errors?.[0].message).sort(),
    ["accepted", "inquiry_limit"]);
  assert.equal(sql("SELECT count(*) FROM inquiries"), "60");

  const react = "mutation($id:UUID!,$kind:ReactionKind!,$selected:Boolean!){react(id:$id,kind:$kind,selected:$selected)}";
  const reactions = "query($id:UUID!){reactions(id:$id){kind count selected}}";
  const like = { id, kind: "LIKE", selected: true };
  forbidden(await graphql(react, like));
  forbidden(await graphql(react, like, adminAuthorization));
  const repeatedLikes = await Promise.all([
    graphql(react, like, otherAuthorization), graphql(react, like, otherAuthorization),
  ]);
  assert.ok(repeatedLikes.every((result) => result.data?.react === true));
  assert.equal((await graphql(react, { ...like, kind: "RELATE" }, otherAuthorization)).data.react, true);
  assert.equal((await graphql(react, { ...like, kind: "LEARN" }, authorization)).data.react, true);
  const counts = (await graphql(reactions, { id })).data.reactions;
  assert.deepEqual(counts.map(({ kind, count, selected }) => [kind, count, selected]).sort(),
    [["learn", 1, false], ["like", 1, false], ["relate", 1, false]]);
  assert.equal((await graphql(reactions, { id }, otherAuthorization)).data.reactions.find(({ kind }) => kind === "like").selected, true);
  assert.equal((await graphql(react, { ...like, selected: false }, otherAuthorization)).data.react, true);

  const discover = "query($after:String,$tags:[UUID!],$popular:Boolean){posts(after:$after,tags:$tags,popular:$popular){items{id} nextCursor}}";
  assert.equal((await graphql(editTags, { id, tags: [firstTag, secondTag] }, authorization)).data.setPostTags, true);
  assert.deepEqual((await graphql(discover, { tags: [firstTag, secondTag] })).data.posts.items, [{ id }]);
  assert.deepEqual((await graphql(discover, { tags: [firstTag, badTag] })).data.posts.items, []);
  assert.equal((await graphql(editTags, { id, tags: [firstTag] }, authorization)).data.setPostTags, true);
  const popular = (await graphql(discover, { popular: true })).data.posts;
  assert.equal(popular.items[0].id, id);
  const nextPopular = (await graphql(discover, { popular: true, after: popular.nextCursor })).data.posts;
  assert.equal(new Set([...popular.items, ...nextPopular.items].map(({ id }) => id)).size, 21);
  assert.match(await (await fetch(`${origin}/en/tags`)).text(), /Browse tags/);

  const requestTag = "mutation($name:String!){requestTag(name:$name,category:REGION,reason:\"Useful for regional examples\")}";
  const tagQueue = "{tagRequests{id name category reason}}";
  const reviewTag = "mutation($id:UUID!,$decision:TagDecision!){reviewTag(id:$id,decision:$decision)}";
  forbidden(await graphql(requestTag, { name: "Test" }));
  forbidden(await graphql(tagQueue, {}, otherAuthorization));
  for (const name of ["Approve this", "Merge this", "Reject this"]) {
    assert.equal((await graphql(requestTag, { name }, otherAuthorization)).data.requestTag, true);
  }
  const requests = (await graphql(tagQueue, {}, adminAuthorization)).data.tagRequests;
  assert.equal(requests.length, 3);
  const flood = await Promise.all([1, 2, 3].map((number) => graphql(requestTag, { name: `Extra ${number}` }, otherAuthorization)));
  assert.deepEqual(flood.map((item) => item.data?.requestTag === true ? "accepted" : item.errors?.[0].message).sort(),
    ["accepted", "accepted", "tag_request_limit"]);
  sql("DELETE FROM tag_requests WHERE name LIKE 'Extra %'");
  const approve = { id: requests[0].id, decision: { approve: { nameJa: "テスト地域", nameEn: "Test region" } } };
  forbidden(await graphql(reviewTag, approve, otherAuthorization));
  const decisions = await Promise.all([graphql(reviewTag, approve, adminAuthorization), graphql(reviewTag, approve, adminAuthorization)]);
  assert.deepEqual(decisions.map(({ data }) => data.reviewTag).sort(), [false, true]);
  assert.equal((await graphql(reviewTag, { id: requests[1].id, decision: { merge: firstTag } }, adminAuthorization)).data.reviewTag, true);
  assert.equal((await graphql(reviewTag, { id: requests[2].id, decision: { reject: true } }, adminAuthorization)).data.reviewTag, true);
  assert.deepEqual((await graphql(tagQueue, {}, adminAuthorization)).data.tagRequests, []);
  assert.equal(sql("SELECT category FROM tags WHERE name_en = 'Test region'"), "region");

  const requestTranslation = "mutation($id:UUID!,$language:String!){requestTranslation(id:$id,language:$language)}";
  const finishTranslation = "mutation($id:UUID!,$language:String!,$text:TranslationText){finishTranslation(id:$id,language:$language,text:$text)}";
  const translationQueue = "{pendingTranslations{postId language originalLanguage body alts}}";
  const readTranslation = "query($id:UUID!){translations(id:$id){language status body alts machine}}";
  const target = { id, language: "ja" };
  forbidden(await graphql(requestTranslation, target));
  forbidden(await graphql(requestTranslation, target, adminAuthorization));
  forbidden(await graphql(translationQueue, {}, authorization));
  forbidden(await graphql(finishTranslation, target, otherAuthorization));
  assert.equal((await graphql(requestTranslation, { ...target, language: "en" }, authorization)).errors[0].message, "invalid_language");
  const sameTranslation = await Promise.all([
    graphql(requestTranslation, target, authorization), graphql(requestTranslation, target, otherAuthorization),
  ]);
  assert.ok(sameTranslation.every((result) => result.data?.requestTranslation === true));
  assert.equal(sql("SELECT sum(count) FROM daily_translations"), "1");
  assert.equal((await graphql(translationQueue, {}, adminAuthorization)).data.pendingTranslations[0].postId, id);
  assert.equal((await graphql(readTranslation, { id })).data.translations[0].status, "pending");

  // The member's own waiting requests are limited apart from the whole queue.
  sql("UPDATE site_settings SET member_pending_translation_limit = 1");
  const own = sql("SELECT requester_uid FROM translations");
  const waiting = own === "local-test-member" ? authorization : otherAuthorization;
  assert.equal((await graphql(requestTranslation, { ...target, id: ids[1] }, waiting)).errors[0].message, "translation_member_queue_full");
  sql("UPDATE site_settings SET member_pending_translation_limit = 5, pending_translation_limit = 2");
  const lastSlot = await Promise.all([ids[1], ids[2]].map((id) => graphql(requestTranslation, { ...target, id }, authorization)));
  assert.deepEqual(lastSlot.map((result) => result.data?.requestTranslation ? "accepted" : result.errors[0].message).sort(),
    ["accepted", "translation_queue_full"]);
  sql("UPDATE site_settings SET pending_translation_limit = 100");
  const pendingId = lastSlot[0].data?.requestTranslation ? ids[1] : ids[2];
  assert.equal((await graphql(finishTranslation, { ...target, id: pendingId }, adminAuthorization)).data.finishTranslation, true);
  assert.equal(sql(`SELECT requester_uid IS NULL FROM translations WHERE post_id = '${pendingId}'`), "t");
  assert.equal((await graphql(readTranslation, { id: pendingId })).data.translations[0].status, "failed");
  assert.equal((await graphql(query, { id: pendingId })).data.post.body.startsWith("Case "), true);
  const used = sql("SELECT count FROM daily_translations WHERE member_uid = 'local-test-member'");
  sql(`UPDATE site_settings SET daily_translation_limit = ${used}`);
  assert.equal((await graphql(requestTranslation, { ...target, id: pendingId }, authorization)).errors[0].message, "translation_daily_limit");
  sql("UPDATE site_settings SET daily_translation_limit = 20");
  assert.equal((await graphql(requestTranslation, { ...target, id: pendingId }, authorization)).data.requestTranslation, true);

  const resultText = { body: "日付形式の間違い", alts: ["最初の画像", "次の画像"], machine: true };
  assert.equal((await graphql(finishTranslation, { ...target, text: { ...resultText, alts: [] } }, adminAuthorization)).errors[0].message, "invalid_alt");
  assert.equal((await graphql(finishTranslation, { ...target, text: resultText }, adminAuthorization)).data.finishTranslation, true);
  assert.equal((await graphql(finishTranslation, target, adminAuthorization)).data.finishTranslation, false);
  assert.equal((await graphql(requestTranslation, target, authorization)).data.requestTranslation, true);
  assert.deepEqual((await graphql(readTranslation, { id })).data.translations, [{ language: "ja", status: "published", ...resultText }]);
  const translatedPage = await (await fetch(`${origin}/ja/posts/${id}`)).text();
  assert.match(translatedPage, /日付形式の間違い/);
  assert.match(translatedPage, /alt="最初の画像"/);
  assert.match(translatedPage, /機械翻訳/);
  assert.match(await (await fetch(`${origin}/ja/posts/${id}?view=original`)).text(), /alt="First screenshot"/);

  const contested = { ...target, id: pendingId, text: { ...resultText, alts: ["最初の画像"] } };
  const [, deletion] = await Promise.all([
    graphql(finishTranslation, contested, adminAuthorization), graphql(remove, { id: pendingId }, authorization),
  ]);
  assert.equal(deletion.data.deletePost, true);
  assert.deepEqual((await graphql(readTranslation, { id: pendingId })).data.translations, []);
  assert.equal(sql(`SELECT count(*) FROM translations WHERE post_id = '${pendingId}'`), "0");


  const saveTag = "mutation($id:UUID,$ja:String!,$en:String!){saveTag(id:$id,nameJa:$ja,nameEn:$en){id nameJa nameEn}}";
  const comparison = { ja: "比較", en: "Comparison" };
  forbidden(await graphql(saveTag, comparison, authorization));
  const inserted = (await graphql(saveTag, comparison, adminAuthorization)).data.saveTag;
  assert.equal((await graphql(saveTag, comparison, adminAuthorization)).errors[0].message, "tag_exists");
  const updated = (await graphql(saveTag, { id: inserted.id, ja: "比較例", en: "Comparisons" }, adminAuthorization)).data.saveTag;
  assert.deepEqual(updated, { id: inserted.id, nameJa: "比較例", nameEn: "Comparisons" });
  assert.equal((await graphql(saveTag, { id: badTag, ...comparison }, adminAuthorization)).errors[0].message, "invalid_tag");
  sql("INSERT INTO tags (name_ja, name_en) SELECT 'テスト' || n, 'Test ' || n FROM generate_series(1,91) n");
  const catalog = await Promise.all([
    graphql(saveTag, { ja: "上限1", en: "Limit 1" }, adminAuthorization),
    graphql(saveTag, { ja: "上限2", en: "Limit 2" }, adminAuthorization),
  ]);
  assert.deepEqual(catalog.map((item) => item.data?.saveTag ? "accepted" : item.errors?.[0].message).sort(),
    ["accepted", "tag_limit"]);
  assert.equal((await graphql("{ tags { id } }")).data.tags.length, 100);
  assert.equal((await graphql(hide, { id }, adminAuthorization)).data.hidePost, true);
  assert.equal((await graphql(hide, { id }, adminAuthorization)).data.hidePost, false);
  assert.equal((await graphql(report, { id }, otherAuthorization)).data.reportPost, false);
  assert.equal((await graphql(query, { id })).data.post, null);
  assert.ok((await graphql(list, { author: ownerId })).data.posts.items.every((item) => item.id !== id));
  assert.equal((await fetch(imageUrl)).status, 404);
  assert.equal((await fetch(`${origin}/en/posts/${id}`)).status, 404);
  assert.equal(sql("SELECT count(*) FROM moderation_actions WHERE actor_uid = 'local-test-admin' AND action = 'hide'"), "1");
  assert.deepEqual((await graphql(adminRead, {}, adminAuthorization)).data.reports, []);
  assert.equal(sql(`SELECT count(*) FROM posts WHERE id = '${id}' AND hidden_at IS NOT NULL`), "1");
  const hidden = "{hiddenPosts{id body}}";
  forbidden(await graphql(hidden));
  forbidden(await graphql(hidden, {}, adminAuthorization));
  assert.deepEqual((await graphql(hidden, {}, otherAuthorization)).data.hiddenPosts, []);
  assert.deepEqual((await graphql(hidden, {}, authorization)).data.hiddenPosts.map((item) => item.id), [id]);
  assert.equal((await graphql(editTags, { id, tags: [] }, authorization)).data.setPostTags, false);
  assert.equal(sql(`SELECT tag_id FROM post_tags WHERE post_id = '${id}'`), firstTag);
  assert.equal((await graphql(remove, { id }, authorization)).data.deletePost, true);
  assert.equal((await graphql(query, { id })).data.post, null);
  assert.equal((await fetch(imageUrl)).status, 404);
  assert.equal((await fetch(`${origin}/en/posts/${id}`)).status, 404);
  assert.equal((await publish("Deleting did not reset the limit")).status, 429);
  const another = await publish("Second account still has quota", otherAuthorization);
  assert.equal(another.status, 201);
  const otherId = (await another.json()).id;
  // The daily limit answers before the image is looked at.
  const invalidImage = new Blob(["not an image"]);
  const atLimit = await publish("Over the limit", authorization, invalidImage);
  assert.equal(atLimit.status, 429);
  assert.match(await atLimit.text(), /daily_limit/);
  // Failed uploads stop further ones, valid or not, after ten within an hour.
  for (let number = 1; number <= 10; number += 1) {
    assert.equal((await publish("Broken image", otherAuthorization, invalidImage)).status, 400, `${number}`);
  }
  const refused = await publish("Valid after failures", otherAuthorization);
  assert.equal(refused.status, 429);
  assert.match(await refused.text(), /upload_attempt_limit/);
  forbidden(await graphql("mutation{withdraw}"));
  forbidden(await graphql("mutation{withdraw}", {}, adminAuthorization));
  assert.equal((await graphql(react, { ...like, id: ids[3] }, otherAuthorization)).data.react, true);
  assert.equal((await graphql(requestTranslation, { ...target, id: otherId }, otherAuthorization)).data.requestTranslation, true);
  assert.equal((await graphql(report, { id: ids[3] }, otherAuthorization)).data.reportPost, true);
  // The verified contract assumes what the delete and its cascades remove and keep.
  const owned = "SELECT id FROM posts WHERE owner_uid = 'local-test-other'";
  const othersRows = () => sql(`SELECT concat_ws(' ',
    (SELECT count(*) FROM identities WHERE firebase_uid <> 'local-test-other'),
    (SELECT count(*) FROM profiles WHERE firebase_uid <> 'local-test-other'),
    (SELECT count(*) FROM posts WHERE owner_uid <> 'local-test-other'),
    (SELECT count(*) FROM post_images WHERE post_id NOT IN (${owned})),
    (SELECT count(*) FROM post_tags WHERE post_id NOT IN (${owned})),
    (SELECT count(*) FROM translations WHERE post_id NOT IN (${owned})),
    (SELECT count(*) FROM reactions WHERE member_uid <> 'local-test-other' AND post_id NOT IN (${owned})),
    (SELECT count(*) FROM reports WHERE post_id NOT IN (${owned})),
    (SELECT count(*) FROM tag_requests),
    (SELECT count(*) FROM daily_posts WHERE owner_uid <> 'local-test-other'),
    (SELECT count(*) FROM daily_translations WHERE member_uid <> 'local-test-other'),
    (SELECT count(*) FROM daily_reports WHERE member_uid <> 'local-test-other'))`);
  const keptRows = othersRows();
  const ownImages = sql(`SELECT string_agg(quote_literal(id), ',') FROM post_images WHERE post_id IN (${owned})`);
  assert.equal((await graphql("mutation{withdraw}", {}, otherAuthorization)).data.withdraw, true);
  assert.equal((await graphql("mutation{withdraw}", {}, otherAuthorization)).data.withdraw, true);
  assert.equal(othersRows(), keptRows);
  for (const [table, column] of [["identities", "firebase_uid"], ["profiles", "firebase_uid"], ["posts", "owner_uid"],
    ["reactions", "member_uid"], ["reports", "reporter_uid"], ["tag_requests", "member_uid"],
    ["daily_posts", "owner_uid"], ["daily_translations", "member_uid"], ["daily_reports", "member_uid"],
    ["translations", "requester_uid"]]) {
    assert.equal(sql(`SELECT count(*) FROM ${table} WHERE ${column} = 'local-test-other'`), "0", table);
  }
  assert.equal(sql(`SELECT count(*) FROM post_images WHERE id IN (${ownImages})`), "0");
  assert.equal(sql(`SELECT count(*) FROM translations WHERE post_id = '${otherId}'`), "0");
  assert.deepEqual((await graphql(reactions, { id: ids[3] })).data.reactions, []);
  assert.deepEqual((await graphql(reportList, {}, adminAuthorization)).data.reports.map((item) => item.postId), [ids[3]]);
  assert.equal(sql(`SELECT reporter_uid IS NULL FROM reports WHERE post_id = '${ids[3]}'`), "t");
  assert.deepEqual((await graphql(readTranslation, { id: otherId })).data.translations, []);
  assert.equal((await graphql(profileRead, { id: remainingHeaders === otherAuthorization ? remainingId : "mixed_id" })).data.profile, null);
  assert.equal((await graphql(query, { id: otherId })).data.post, null);
  assert.equal((await graphql(access, {}, otherAuthorization)).data.account.status, "WITHDRAWN");
  forbidden(await graphql(register, { id: "retry-signup", name: "Retry" }, otherAuthorization));

  console.log("Registration, account separation, moderation, inquiries, tags, profiles, timelines, reactions, translations, quotas, withdrawal, images and SSR passed.");
} finally {
  for (const id of ids) await graphql(remove, { id }, authorization);
}
