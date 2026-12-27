# ACLIV Web read API

## Connect once

Use a fresh private Bash session with curl ≥ 7.55 and jq ≥ 1.6. Run blocks in order as needed. Stop on any failure. The user configures `ACLIV_BASE_URL` and the server's startup `ACLIV_WEB_PASSWORD` through secure environment settings. No separate token is required. In a container, loopback reaches the container itself. Never enable tracing or print variables. Close the session after use.

Use HTTPS or exact loopback HTTP by default. Only use a remote `http://` URL explicitly configured by the user on a trusted network. The server must also enable `ACLIV_WEB_SKILL_ALLOW_HTTP=1`. Check the public auth configuration before sending credentials. HTTP allows interception and tampering, including changes to this configuration. Never retry HTTPS failures over HTTP.

The helper accepts only the listed routes under `/api/`. GET arguments are encoded individually. Login and three search POSTs take JSON. Health returns `{ok:true}` directly. Other successes wrap `data` with `ok:true`. Curl rejects HTTP errors and jq checks for one success and HTTP 200. Keep raw output inside pipelines or shell variables. Only the login encoder receives the password via its environment. Curl reads the JSON and Bearer header from separate input streams.

```bash
set +ax
set -o pipefail
export -n ACLIV_WEB_PASSWORD acliv_token acliv_origin
base=${ACLIV_BASE_URL-http://127.0.0.1:17860}
base=${base%/}
acliv_token=''
acliv_origin=''
acliv_http() {
  local route=$1 header='' body='' arg
  local -a opts=()
  shift
  [[ $base =~ ^https?://([a-zA-Z0-9-]+(\.[a-zA-Z0-9-]+)*|\[::1\])(:[0-9]{1,5})?$ ]] || {
    echo 'Check ACLIV_BASE_URL (trusted service origin required)' >&2; return 1; }
  case $route in
    health|auth/config|app/version) ;;
    auth/login)
      [[ -n ${acliv_user-} && -n ${ACLIV_WEB_PASSWORD-} && $base == "$acliv_origin" ]] || return 1
      body=$(ACLIV_WEB_PASSWORD=$ACLIV_WEB_PASSWORD jq -cn --argjson user "$acliv_user" \
        '{username:$user,password:env.ACLIV_WEB_PASSWORD,scope:"readOnly"}') || return 1 ;;
    auth/verify|search/index/status|search/index/changes|search/index/projects|search/index/sessions/page|search/content|search/index/session/messages|search/index/sessions/by-paths)
      [[ -n $acliv_token && $base == "$acliv_origin" ]] || return 1
      header="Authorization: Bearer $acliv_token" ;;
    *) return 1 ;;
  esac
  case $route in
    auth/login) opts=(-H 'Content-Type: application/json' --data-binary @-) ;;
    search/content|search/index/session/messages|search/index/sessions/by-paths)
      [[ $# == 1 && -n $1 ]] || return 1
      body=$1
      opts=(-H 'Content-Type: application/json' --data-binary @-) ;;
    *) opts=(-G)
       for arg in "$@"; do opts+=(--data-urlencode "$arg"); done ;;
  esac
  command curl -q -gfsS --no-location --noproxy '*' --connect-timeout 5 --max-time 60 -H @/dev/fd/3 \
    "${opts[@]}" -w '\n%{http_code}' "$base/api/$route" 3<<<"$header" <<<"$body" |
    jq -cse --arg route "$route" '
      if length == 2 and .[1] == 200 and .[0].ok == true then
        .[0] | if $route == "health" then . else .data end
      else error("Expected ACLIV success") end'
}
acliv_connect() {
  local acliv_user token remote_http=false
  acliv_token=''
  acliv_origin=''
  if [[ $base == http://* && ! $base =~ ^http://(127\.0\.0\.1|localhost|\[::1\])(:[0-9]{1,5})?$ ]]; then
    remote_http=true
  fi
  [[ -n ${ACLIV_WEB_PASSWORD-} ]] || { echo 'Configure ACLIV_WEB_PASSWORD securely' >&2; return 1; }
  acliv_http health || return 1
  acliv_user=$(acliv_http auth/config | jq -ce --argjson remote "$remote_http" '
    if $remote and .skillAllowHttp!=true then error("Remote HTTP disabled. Use HTTPS or enable ACLIV_WEB_SKILL_ALLOW_HTTP on a trusted server.")
    elif .authEnabled==true and (.username|type)=="string" and (.username|length)>0
    then .username else error("Authenticated ACLIV required") end') || return 1
  acliv_origin=$base
  token=$(acliv_http auth/login | jq -er '
    if .scope=="readOnly" and (.token|type)=="string" then .token
    else error("Read-only login required") end') || return 1
  [[ $token =~ ^[a-zA-Z0-9._~+/-]+=*$ ]] || return 1
  acliv_token=$token
  acliv_http auth/verify | jq -e --argjson user "$acliv_user" '.username==$user and .scope=="readOnly"' || {
    acliv_token=''; echo 'Read-only verification failed' >&2; return 1; }
}
acliv_connect && unset ACLIV_WEB_PASSWORD
```

For version diagnostics, index-wide counts and freshness, use these individually. Missing sync times mean unknown. `ready` alone cannot establish search compatibility. `changed:true`, old sync times or recent errors can indicate missing history.

```bash
acliv_http app/version | jq '{version,runtime,buildRef}'
acliv_http search/index/status | jq '{ready,sourcesCount,projectsCount,sessionsCount,messagesCount,sources:(.sources // []),lastIndexedAt,lastSuccessfulSyncAt,lastErrorAt,errorCount,serverNowMs,serverTimezoneOffsetMinutes}'
acliv_http search/index/changes | jq '{changed,indexedSourceMtime,latestSourceMtime}'
```

## Find projects and sessions

Set `provider` to an indexed provider ID or leave empty for all. Select the matching project by zero-based position in the full list, sorted by session count. Use `project=''` for all. Keep returned values in variables. Never splice retrieved strings into command text or jq programs. The example screens common sensitive text heuristically. Omit free text entirely for sensitive sources.

```bash
provider=''
projects=$(acliv_http search/index/projects "providerId=$provider")
jq '.[:3] | map({project,projectName,sessionsCount})' <<<"$projects"
project=$(jq -er '.[0].project' <<<"$projects")
safe='def screen: if type=="string" and test("(?i)bearer |password|secret|api[_-]?key|token|private key|sk-[a-z0-9_-]{12,}|[^ ]+@[^ ]+") then "[withheld]" else . end;'
meta='def meta: {providerId,sessionId,project,title:(.title|screen),createdAt,lastActiveAt,messageCount,sourceMissing};'
offset=0
page=$(acliv_http search/index/sessions/page "providerId=$provider" "projectPath=$project" limit=10 "offset=$offset")
jq "$safe$meta"'{totalCount,items:[.items[] | meta]}' <<<"$page"
offset=$(jq --argjson n "$offset" '$n + (.items|length)' <<<"$page")
```

Repeat from `page=` until the page is empty or offset reaches `totalCount`. Results are newest activity first. There is no date filter here. `sourceMissing` flags missing original material. For a tail read, select a row and skip search.

```bash
selection=$(jq -ce '.items[0] // error("Empty page") | {providerId,sourcePath,sessionId,anchors:[]}' <<<"$page")
```

## Search and group messages

Use a nonblank `query`, `sortBy` of `relevance` or `recent`, and a small `limit`. Optional `sinceTs` is inclusive Unix milliseconds, with fallback to session activity or creation when message time is absent. `totalCount` counts matching messages. Each group below represents one session on this page.

```bash
query='GPUI'
since=null
search_offset=0
request=$(jq -cn --arg query "$query" --arg providerId "$provider" --arg projectPath "$project" --argjson sinceTs "$since" --argjson offset "$search_offset" \
  '{query:$query,providerId:$providerId,projectPath:$projectPath,sinceTs:$sinceTs,sortBy:"relevance",limit:10,offset:$offset}')
results=$(acliv_http search/content "$request" | jq -ce --argjson offset "$search_offset" '
  if (.hits|length)>0 and .hits[0].rank!=($offset+1) then error("Search page changed or offset unsupported") else . end |
  {totalCount,groups:(.hits | group_by([.providerId,.sourcePath]) | sort_by(map(.rank)|min))}')
search_offset=$(jq --argjson n "$search_offset" '$n + ([.groups[] | length] | add // 0)' <<<"$results")
jq "$safe"'
  def preview: gsub("</?mark>";"") | if startswith("…") then "[withheld]" else screen end;
  {totalCount,groups:[.groups[] | {providerId:.[0].providerId,sessionId:.[0].sessionId,
    title:(.[0].sessionTitle|screen),hits:map({seq,messageRole,messageTimestamp,snippet:(.snippet|preview)})}]}' <<<"$results"
selection=$(jq -ce '.groups[0] // error("No hits") | {providerId:.[0].providerId,sourcePath:.[0].sourcePath,sessionId:.[0].sessionId,anchors:map(.seq)}' <<<"$results")
```

For more matches, repeat from `request=` without resetting `search_offset`. Stop on an empty page or when `search_offset` reaches `totalCount`. Older servers may ignore the offset. Stop on a rank mismatch and narrow the query. Deduplicate by provider, source path and sequence across pages, especially if the index changes.

A snippet missing its beginning may have lost the label identifying a password or key. Keep these previews withheld. Use the hit sequence to screen the complete message before selecting an excerpt.

Choose the relevant group instead of `0` when needed. Optionally hydrate metadata for all matching paths from that provider. Match by provider and path, since response order may differ.

```bash
batch=$(jq -c --argjson s "$selection" '{providerId:$s.providerId,sourcePaths:[.groups[][0] | select(.providerId==$s.providerId) | .sourcePath]}' <<<"$results")
acliv_http search/index/sessions/by-paths "$batch" | jq "$safe$meta"'map(meta)'
jq -r --arg base "$base" '$base + "/" + (.sessionId|@uri)' <<<"$selection"
```

## Read one session

Only `providerId` and `sourcePath` go to the server. It returns all visible messages in ascending `seq`. Select **array positions** around exact matches, merging overlaps, or take the last ten rows for empty `anchors`. For reports, set `period` to `[startMs,endMs]` in Unix milliseconds. This overrides anchors and excludes the end and undated messages. Report unknown times separately.

```bash
key=$(jq -ce '{providerId,sourcePath}' <<<"$selection")
anchors=$(jq -ce '.anchors' <<<"$selection")
period=null
acliv_http search/index/session/messages "$key" | jq -Mce --argjson anchors "$anchors" --argjson period "$period" --arg term "${query-}" "$safe"'
  def fit($cap):
    if (tojson|length) < 16000 then .
    elif $cap < 1 then error("Narrow the window")
    else .clipped=true | .items |= map(
      .seq as $s | (if $period==null and ($anchors|index($s))!=null then $cap else ($cap/2|floor) end) as $k |
      if (.content|length) <= $k then . else
        (if $period!=null then 0 elif $anchors==[] then (.content|length)-$k
         elif $term!="" then [0,((.content|index($term) // 0)-($k/3|floor))]|max else 0 end) as $start |
        .content=.content[$start:($start+$k)] | .clipped=true end) | fit($cap/2|floor) end;
  length as $n | map(.seq) as $seqs |
  (if $period!=null then [range($n) as $i | .[$i].ts | select(.!=null and .>=$period[0] and .<$period[1]) | $i]
   elif $anchors==[] then [range(([0,$n-10]|max);$n)]
   else [$anchors[] as $a | ($seqs|index($a) // error("Anchor missing")) as $i |
     range(([0,$i-5]|max);([$n,$i+6]|min))] | unique end) as $positions |
  {clipped:false,hasEarlier:($positions[0]>0),hasLater:($positions!=[] and $positions[-1]<($n-1)),
   items:[$positions[] as $i | .[$i] | {seq,role,kind,ts,isError,truncated,
     content:(if .role=="tool" then "[tool output withheld]" else (.content|screen) end)}]} | fit(8000)'
```

Compact JSON including newline fits 16,000 characters. `clipped` marks local text cuts within the selected windows, separate from indexed `truncated`. Split dense ranges or reduce anchors if metadata alone exceeds the budget. To continue, use a returned boundary `seq` as the next anchor, for example `anchors='[135]'`.

## Stop conditions

- On 401 or 403, stop and check the configured origin and credentials privately. On connectivity, TLS, redirect or invalid response errors, check the service and version. Never bypass TLS or try another host.
- On 400 or 422, check argument names and types. On a message 404 or missing anchor, locate the session again. A 5xx or `{ok:false,error,code?}` is a failure. Report sanitized status only.
- For empty pages, groups or messages, stop before selecting a row. Check index status and changes. If unready or empty, explain that the user needs an indexed deployment. Never refresh, rebuild or read raw files. With a healthy index, verify project and time filters before broadening the search.
