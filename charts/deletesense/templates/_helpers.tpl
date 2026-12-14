{{- define "deletesense.name" -}}
{{- printf "%s-deletesense" .Release.Name | trunc 63 | trimSuffix "-" -}}
{{- end -}}
{{- define "deletesense.selector" -}}
app.kubernetes.io/name: deletesense
app.kubernetes.io/instance: {{ .Release.Name | quote }}
{{- end -}}
