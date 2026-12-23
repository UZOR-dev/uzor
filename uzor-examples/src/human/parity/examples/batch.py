"""One live HUS command per ordinary case. No guest or report-file fallback."""
import json
import subprocess
import time

PLANES = ("a", "b", "hits", "pixels")


def pid_client(exe, pid, *, env=None, cwd=None):
    """Use a materialized uzor-dev with the already selected viewer PID."""
    def dev(*params):
        command = [exe, "--app", "uzor-hus-parity", "--pid", str(pid), *params]
        p = subprocess.run(command, cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=65,
                           creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        result = json.loads(p.stdout)
        if p.returncode or not result.get("ok"):
            raise RuntimeError(result.get("error", "failed HUS request"))
        return result["result"]
    return dev


def run_case(dev, index, case_id, *, pid, save=None, timeout=180, slice_ms=None):
    """Use the same dev callable as compare_hus after cursor visible=true.

    Save the returned evidence before validation. A broken transport is never
    retried as a successful run. Extra calls only continue a yielded command.
    """
    cmd = dict(id="hus-run-case", case_id=case_id, images=True)
    if index is not None:
        cmd["index"] = index
    if slice_ms is not None:
        cmd["slice_ms"] = slice_ms
    start = time.monotonic()
    session = None
    previous = None
    for call in range(1, 516):
        if time.monotonic()-start >= timeout:
            raise TimeoutError(f"{case_id} incomplete, inspect hus-run-status on PID {pid}")
        try:
            result = dev("app-command", "cmd="+json.dumps(cmd, separators=(",", ":")))
        except Exception as error:
            if save is not None:
                save(dict(case_id=case_id, process_id=pid, session_id=session, complete=False,
                          missing=[str(error)], last_response=previous))
            raise
        if save is not None:
            save(result)
        if (result["process_id"] != pid or result["case_id"] != case_id
                or index is not None and result["index"] != index
                or session is not None and result["session_id"] != session
                or result["calls"] != call):
            raise RuntimeError(f"{case_id} wrong HUS process, source or continuation")
        session = result["session_id"]
        if not result["pending"]:
            return result
        token = result.get("continuation")
        if not token or result["complete"] or result["missing"]:
            raise RuntimeError(f"{case_id} invalid partial HUS response")
        cmd = dict(id="hus-run-case", case_id=case_id, continuation=token)
        previous = result
    raise RuntimeError(f"{case_id} exceeded continuation limit")


def verified_report(batch, expected, gpu=None):
    """Return a separate v1 dictionary, PNG dictionary and optional GPU links."""
    name = expected["case_id"]
    replay = batch["replay"]
    if (batch["case_id"] != name or batch["pending"] or not batch["complete"]
            or batch["missing"] or not replay["checked"] or not replay["matched"]):
        raise RuntimeError(f"{name} incomplete HUS run: {batch.get('error')}")
    points = batch["checkpoints"]
    if (len(points) != expected["total"]+1 or batch["total"] != expected["total"]
            or gpu is not None and len(gpu) != len(points)):
        raise RuntimeError(f"{name} incomplete HUS timeline")
    linked = []
    for pos, point in enumerate(points):
        ids = point["frame_ids"]
        if (point["position"] != pos or point["case_id"] != name or point["missing"]
                or point["backend"] != "urx-cpu" or len(ids) != 2):
            raise RuntimeError(f"{name} invalid HUS checkpoint {pos}")
        if gpu is not None:
            if ids != gpu[pos]["cpu_ids"]:
                raise RuntimeError(f"{name} first CPU link mismatch at {pos}: {ids} vs {gpu[pos]['cpu_ids']}")
            linked.append(dict(position=pos, hus=ids, gpu=gpu[pos]["frame_ids"]))
    observed = dict(batch["final"])
    images = observed.pop("images")
    if (set(images) != set(PLANES) or observed["pixels"]["frame_ids"] != points[-1]["frame_ids"]
            or replay["frame_ids"] != points[-1]["frame_ids"] or observed["case_id"] != name
            or observed["position"] != expected["total"] or observed["missing"]):
        raise RuntimeError(f"{name} inconsistent HUS final report")
    if batch["first_failure"] and not expected["first"]:
        raise RuntimeError(f"{name} unexpected HUS incident: {batch['first_failure']}")
    return observed, images, linked


def compare_hus_case(dev, pid, index, pair, gpu, compare, save):
    """Drop into the comparison loop. Keep the existing special input checks.

    'compare' is the caller's v1 comparison function. 'save' records the full
    response including an earlier failure even if verification raises.
    """
    expected, images = pair
    name = expected["case_id"]
    batch = run_case(dev, index, name, pid=pid, save=save)
    actual, planes, linked = verified_report(batch, expected, gpu)
    if planes != images:
        raise RuntimeError(f"{name} HUS PNG planes differ")
    transport = []
    compare(expected, actual, f"{name}.hus", transport)
    return linked, transport
