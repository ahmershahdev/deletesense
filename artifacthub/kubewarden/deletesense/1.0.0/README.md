# DeleteSense for Kubewarden

DeleteSense checks direct references before a Kubernetes Secret, ConfigMap or Service is deleted.
Start in monitor mode and scope enforcement to the namespaces you intend to protect.
The policy allows cleanup by Kubernetes controllers, dry runs and deletions in terminating namespaces.

See the [admission guide](https://github.com/ahmershahdev/deletesense/blob/main/docs/admission.md)
for installation, read permissions and help choosing between the policy and the graph webhook.
