const examples = {
  secret: {
    kind: 'Secret', name: 'checkout-token', impact: 'restart', label: 'On restart',
    explanation: 'New pods that need this Secret can fail to start.',
    references: [
      ['Deployment', 'checkout-api', 'spec.template.spec.containers[0].env[0].valueFrom.secretKeyRef.name'],
      ['CronJob', 'receipt-sync', 'spec.jobTemplate.spec.template.spec.volumes[0].secret.secretName'],
      ['Deployment', 'worker', 'spec.template.spec.containers[0].envFrom[0].secretRef.name'],
    ],
  },
  config: {
    kind: 'ConfigMap', name: 'display-options', impact: 'degraded', label: 'Degraded',
    explanation: 'New pods can start with application defaults when the optional configuration is missing.',
    references: [
      ['Deployment', 'storefront', 'spec.template.spec.containers[0].envFrom[0].configMapRef.name'],
    ],
  },
  service: {
    kind: 'Service', name: 'checkout', impact: 'now', label: 'Now',
    explanation: 'The Ingress loses its backend for checkout traffic.',
    references: [
      ['Ingress', 'storefront', 'spec.rules[0].http.paths[0].backend.service.name'],
    ],
  },
};

const byId = (id) => document.getElementById(id);

function element(tag, value) {
  const item = document.createElement(tag);
  item.textContent = value;
  return item;
}

function render({ kind, name, impact, label, explanation, references }) {
  byId('target-kind').textContent = kind;
  byId('target-name').textContent = name;
  byId('effect').textContent = label;
  byId('effect').dataset.impact = impact;
  byId('count').textContent = references.length === 1 ? '1 reference' : `${references.length} references`;
  byId('explanation').textContent = explanation;
  byId('result').classList.toggle('single', references.length === 1);
  byId('nodes').replaceChildren(...references.map(([type, resource]) => {
    const node = document.createElement('li');
    node.className = 'node';
    node.append(element('small', type), element('strong', resource));
    return node;
  }));
  byId('fields').replaceChildren(...references.map(([, resource, field]) => {
    const row = document.createElement('li');
    row.append(element('strong', resource), element('code', field));
    return row;
  }));
}

const scenarios = byId('scenarios');
scenarios.addEventListener('change', ({ target }) => {
  if (Object.hasOwn(examples, target.value)) render(examples[target.value]);
});
render(examples[scenarios.querySelector(':checked').value]);
scenarios.hidden = false;
