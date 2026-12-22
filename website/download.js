// Download choice. The amounts are plain links to PayPal.
{
  const L = JSON.parse(document.getElementById('download-texts').textContent);
  const status = document.getElementById('status');
  const system = /Windows/.test(navigator.userAgent)
    ? 'windows'
    : /Linux|X11/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent)
      ? 'linux'
      : 'macos';
  document.getElementById(`os-${system}`).checked = true;
  const hint = () => {
    const chosen = document.querySelector('[name=os]:checked').value;
    for (const el of document.querySelectorAll('[data-hint]')) el.hidden = el.dataset.hint !== chosen;
  };
  document.querySelector('.os').addEventListener('change', hint);
  hint();
  document.querySelector('.pay').addEventListener('click', (event) => {
    const button = event.target.closest('.button');
    if (!button) return;
    const file = document.querySelector('[name=os]:checked').dataset.file;
    const amount = button.dataset.amount;
    const link = Object.assign(document.createElement('a'), {
      href: `${L.root}downloads/${file}`,
      download: '',
      textContent: L.again,
    });
    status.replaceChildren(amount ? L.paid : L.free, ' ', link);
    link.click();
  });
}
