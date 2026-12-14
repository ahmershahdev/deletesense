import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


KWCTL = os.environ.get("KWCTL", "kwctl")

REQUEST = {
    "uid": "deletesense-test",
    "kind": {"group": "", "version": "v1", "kind": "Service"},
    "resource": {"group": "", "version": "v1", "resource": "services"},
    "namespace": "payments",
    "name": "api",
    "operation": "DELETE",
    "userInfo": {"username": "test-operator"},
}

INGRESS = """!KubernetesListResourceNamespace
api_version: networking.k8s.io/v1
kind: Ingress
namespace: payments
field_masks: [imagePullSecrets, metadata.name, metadata.namespace, spec]
"""

NAMESPACE = """!KubernetesGetResource
api_version: v1
kind: Namespace
name: payments
disable_cache: true
field_masks: [metadata.deletionTimestamp, status.phase]
"""


def exchange(request, **response):
    return {"type": "Exchange", "request": request, "response": response}


def success(request, payload):
    return exchange(request, type="Success", payload=json.dumps(payload))


def evaluate(work, request, *interactions):
    request_path = work / "request.json"
    context_path = work / "context.yaml"
    request_path.write_text(json.dumps(request), encoding="utf-8")
    context_path.write_text(json.dumps(interactions), encoding="utf-8")
    return json.loads(subprocess.check_output([
        KWCTL, "run", "--allow-context-aware",
        "--allowed-host-capabilities",
        "kubernetes/list_resources_by_namespace", "kubernetes/get_resource",
        "--request-path", request_path,
        "--replay-host-capabilities-interactions", context_path,
        work / "policy.wasm",
    ]))


def main(wasm, annotated):
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        subprocess.run([
            KWCTL, "annotate", "--metadata-path", "policy/metadata.yaml",
            "--output-path", work / "policy.wasm", wasm,
        ], check=True)
        ingresses = success(INGRESS, {
            "metadata": {},
            "items": [{
                "metadata": {"name": "api", "namespace": "payments"},
                "spec": {"defaultBackend": {"service": {"name": "api", "port": {"number": 443}}}},
            }],
        })

        result = evaluate(work, REQUEST, ingresses, success(NAMESPACE, {"status": {"phase": "Active"}}))
        assert result["allowed"] is False, result
        assert result["status"]["code"] == 403, result
        assert "1 direct references" in result["status"]["message"], result

        result = evaluate(work, dict(REQUEST, name="unused"), ingresses)
        assert result["allowed"] is True and not result.get("warnings"), result

        result = evaluate(work, REQUEST, ingresses, success(NAMESPACE, {"status": {"phase": "Terminating"}}))
        assert result["allowed"] is True and not result.get("warnings"), result

        result = evaluate(work, REQUEST, exchange(INGRESS, type="Error", message="permission denied"))
        assert result["allowed"] is True and "impact is unknown" in result["warnings"][0], result

        Path(annotated).write_bytes((work / "policy.wasm").read_bytes())
        print("Kubewarden WebAssembly admission checks passed")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
