#!/usr/bin/env bash
# Samples the Overglot process tree from /proc, separating the app from the
# capture child. Run scripts/perf-snapshot.sh --help for usage.
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: perf-snapshot.sh (--pid PID | --name NAME) [options]

Samples a running Overglot process and its descendants for a fixed window and
prints per-process and aggregate CPU, memory, thread, and context-switch data.

Options:
  --pid PID          Sample this process and its descendants.
  --name NAME        Find one process by its /proc/<pid>/comm name.
  --duration SECONDS Measurement window, after the first sample (default: 30).
  --interval SECONDS Sampling interval (default: 1).
  --self-check       Verify the /proc sampling path with a short-lived child.
  -h, --help         Show this help.

The script never starts Overglot. Capture needs a live portal session, so the
application is launched separately.
EOF
}

pid=""
name=""
duration=30
interval=1
self_check=0

while (($#)); do
  case "$1" in
    --pid)
      pid="${2:?--pid needs a value}"
      shift 2
      ;;
    --name)
      name="${2:?--name needs a value}"
      shift 2
      ;;
    --duration)
      duration="${2:?--duration needs a value}"
      shift 2
      ;;
    --interval)
      interval="${2:?--interval needs a value}"
      shift 2
      ;;
    --self-check)
      self_check=1
      shift
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    *)
      echo "unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [[ ! $duration =~ ^[1-9][0-9]*$ ]]; then
  echo "--duration must be a positive integer number of seconds" >&2
  exit 2
fi
if [[ ! $interval =~ ^[1-9][0-9]*$ ]]; then
  echo "--interval must be a positive integer number of seconds" >&2
  exit 2
fi

# Reads /proc/<pid>/stat into STAT_PPID, STAT_UTIME, STAT_STIME.
read_stat() {
  local pid=$1 stat rest
  [[ -r /proc/$pid/stat ]] || return 1
  stat=$(</proc/"$pid"/stat) || return 1
  # Strip the "pid (comm) " prefix. The comm field may contain spaces and
  # parentheses, so split at the last closing parenthesis.
  rest=${stat##*) }
  # shellcheck disable=SC2086
  set -- $rest
  STAT_PPID=$2
  STAT_UTIME=${12}
  STAT_STIME=${13}
}

# Reads /proc/<pid>/status into STATUS_RSS, STATUS_THREADS, STATUS_CTX.
read_status() {
  local pid=$1 rss threads ctx
  [[ -r /proc/$pid/status ]] || return 1
  read -r rss threads ctx < <(
    awk '
      /^VmRSS:/ { rss = $2 }
      /^Threads:/ { threads = $2 }
      /^voluntary_ctxt_switches:/ { ctx += $2 }
      /^nonvoluntary_ctxt_switches:/ { ctx += $2 }
      END { print rss + 0, threads + 0, ctx + 0 }
    ' /proc/"$pid"/status
  ) || return 1
  [[ $rss =~ ^[0-9]+$ && $threads =~ ^[0-9]+$ && $ctx =~ ^[0-9]+$ ]] || return 1
  STATUS_RSS=$rss
  STATUS_THREADS=$threads
  STATUS_CTX=$ctx
}

self_check() {
  local child utime_before stime_before utime_after stime_after
  local rss threads ctx
  /bin/sh -c 'while :; do :; done' &
  child=$!
  trap 'kill "$child" 2>/dev/null || true; wait "$child" 2>/dev/null || true' EXIT
  sleep 0.05
  read_stat "$child" || {
    echo "self-check failed: cannot read /proc/$child/stat" >&2
    return 1
  }
  utime_before=$STAT_UTIME
  stime_before=$STAT_STIME
  read_status "$child" || {
    echo "self-check failed: cannot read /proc/$child/status" >&2
    return 1
  }
  rss=$STATUS_RSS
  threads=$STATUS_THREADS
  ctx=$STATUS_CTX
  sleep 0.2
  read_stat "$child" || {
    echo "self-check failed: child disappeared while sampling" >&2
    return 1
  }
  utime_after=$STAT_UTIME
  stime_after=$STAT_STIME
  kill "$child" 2>/dev/null || true
  wait "$child" 2>/dev/null || true
  trap - EXIT

  if ((utime_after + stime_after <= utime_before + stime_before)); then
    echo "self-check failed: CPU ticks did not advance" >&2
    return 1
  fi
  if ((rss <= 0 || threads <= 0)); then
    echo "self-check failed: RSS or thread count is empty" >&2
    return 1
  fi
  if [[ ! $ctx =~ ^[0-9]+$ ]]; then
    echo "self-check failed: context-switch fields are empty" >&2
    return 1
  fi
  echo "perf-snapshot self-check passed (cpu ticks, rss, threads, context switches)"
}

if ((self_check)); then
  self_check
  exit
fi

if [[ -n $pid && -n $name ]]; then
  echo "use either --pid or --name, not both" >&2
  exit 2
fi
if [[ -z $pid && -z $name ]]; then
  echo "one of --pid or --name is required" >&2
  usage >&2
  exit 2
fi

clk_tck=$(getconf CLK_TCK)
if [[ ! $clk_tck =~ ^[1-9][0-9]*$ ]]; then
  echo "getconf CLK_TCK returned an invalid value: $clk_tck" >&2
  exit 1
fi

if [[ -n $pid ]]; then
  if [[ ! -r /proc/$pid/stat ]]; then
    echo "no process with pid $pid" >&2
    exit 1
  fi
  target=$pid
else
  matches=()
  for dir in /proc/[0-9]*; do
    [[ -r $dir/comm ]] || continue
    if [[ $(<"$dir/comm") == "$name" ]]; then
      matches+=("${dir#/proc/}")
    fi
  done
  if ((${#matches[@]} == 0)); then
    echo "no process named $name" >&2
    exit 1
  fi
  if ((${#matches[@]} > 1)); then
    echo "more than one process named $name (${matches[*]}); use --pid" >&2
    exit 1
  fi
  target=${matches[0]}
fi

declare -A parent_of=()
declare -A first_ns=() last_ns=()
declare -A base_utime=() base_stime=() cur_utime=() cur_stime=()
declare -A base_ctx=() cur_ctx=()
declare -A rss_kb=() thread_count=() comm_of=() role_of=()
declare -a order=()

load_process_table() {
  local dir process
  parent_of=()
  for dir in /proc/[0-9]*; do
    process=${dir#/proc/}
    read_stat "$process" || continue
    parent_of[$process]=$STAT_PPID
  done
}

collect_tree() {
  local root=$1 process child
  local -a queue=("$root")
  local -A in_tree=([$root]=1)
  while ((${#queue[@]})); do
    process=${queue[0]}
    queue=("${queue[@]:1}")
    for child in "${!parent_of[@]}"; do
      if [[ -z ${in_tree[$child]+x} && ${parent_of[$child]} == "$process" ]]; then
        in_tree[$child]=1
        queue+=("$child")
      fi
    done
  done
  printf '%s\n' "${!in_tree[@]}"
}

sample_process() {
  local process=$1 now=$2
  read_stat "$process" || return 1
  local utime=$STAT_UTIME stime=$STAT_STIME
  read_status "$process" || return 1
  if [[ -z ${first_ns[$process]+x} ]]; then
    first_ns[$process]=$now
    base_utime[$process]=$utime
    base_stime[$process]=$stime
    base_ctx[$process]=$STATUS_CTX
    comm_of[$process]=$(</proc/"$process"/comm) || comm_of[$process]="?"
    if [[ $process == "$target" ]]; then
      role_of[$process]=target
    else
      role_of[$process]=child
    fi
    order+=("$process")
  fi
  last_ns[$process]=$now
  cur_utime[$process]=$utime
  cur_stime[$process]=$stime
  cur_ctx[$process]=$STATUS_CTX
  rss_kb[$process]=$STATUS_RSS
  thread_count[$process]=$STATUS_THREADS
}

sample_tree() {
  local now=$1 process
  load_process_table
  while IFS= read -r process; do
    [[ -n $process ]] || continue
    sample_process "$process" "$now" || true
  done < <(collect_tree "$target" | sort -n)
}

format_cpu_percent() {
  awk -v ticks="$1" -v hz="$clk_tck" -v ns="$3" 'BEGIN {
    if (ns <= 0) { print "0.00"; exit }
    printf "%.2f", (ticks / hz) * 100 / (ns / 1000000000)
  }'
}

format_seconds() {
  awk -v ticks="$1" -v hz="$clk_tck" 'BEGIN { printf "%.2f", ticks / hz }'
}

format_ctx_rate() {
  awk -v switches="$1" -v ns="$2" 'BEGIN {
    if (ns <= 0) { print "0.0"; exit }
    printf "%.1f", switches / (ns / 1000000000)
  }'
}

start_ns=$(date +%s%N)
end_ns=$((start_ns + duration * 1000000000))
sample_tree "$start_ns"

while :; do
  now_ns=$(date +%s%N)
  ((now_ns >= end_ns)) && break
  remaining_ns=$((end_ns - now_ns))
  interval_ns=$((interval * 1000000000))
  ((interval_ns > remaining_ns)) && interval_ns=$remaining_ns
  sleep "$(awk -v ns="$interval_ns" 'BEGIN { printf "%.3f", ns / 1000000000 }')"
  sample_tree "$(date +%s%N)"
done

end_ns=$(date +%s%N)
sample_tree "$end_ns"
elapsed_ns=$((end_ns - start_ns))

if ((${#order[@]} == 0)); then
  echo "no process in the tree of pid $target could be sampled" >&2
  exit 1
fi

printf '# window_ms=%s clk_tck=%s target_pid=%s\n' \
  "$((elapsed_ns / 1000000))" "$clk_tck" "$target"
printf '%-8s %7s %-20s %8s %8s %7s %8s %7s %10s\n' \
  ROLE PID PROCESS CPU% USER_S SYS_S RSS_KB THREADS CTX_SW/s

total_utime=0
total_stime=0
total_ctx=0
total_rss=0
total_threads=0

for process in "${order[@]}"; do
  utime=$((cur_utime[$process] - base_utime[$process]))
  stime=$((cur_stime[$process] - base_stime[$process]))
  ctx=$((cur_ctx[$process] - base_ctx[$process]))
  ((utime < 0)) && utime=0
  ((stime < 0)) && stime=0
  ((ctx < 0)) && ctx=0

  total_utime=$((total_utime + utime))
  total_stime=$((total_stime + stime))
  total_ctx=$((total_ctx + ctx))
  total_rss=$((total_rss + rss_kb[$process]))
  total_threads=$((total_threads + thread_count[$process]))

  printf '%-8s %7s %-20s %8s %8s %7s %8s %7s %10s\n' \
    "${role_of[$process]}" "$process" "${comm_of[$process]}" \
    "$(format_cpu_percent "$((utime + stime))" 0 "$elapsed_ns")" \
    "$(format_seconds "$utime")" \
    "$(format_seconds "$stime")" \
    "${rss_kb[$process]}" "${thread_count[$process]}" \
    "$(format_ctx_rate "$ctx" "$elapsed_ns")"
done

printf '%-8s %7s %-20s %8s %8s %7s %8s %7s %10s\n' \
  total - all \
  "$(format_cpu_percent "$((total_utime + total_stime))" 0 "$elapsed_ns")" \
  "$(format_seconds "$total_utime")" \
  "$(format_seconds "$total_stime")" \
  "$total_rss" "$total_threads" \
  "$(format_ctx_rate "$total_ctx" "$elapsed_ns")"
