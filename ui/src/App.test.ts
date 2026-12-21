import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, expect, test } from 'vitest';
import App from './App.svelte';

afterEach(cleanup);

test('shows the product name and the empty state', () => {
  render(App);
  expect(screen.getByRole('heading', { level: 1 }).textContent).toBe(__APP_NAME__);
  expect(screen.getByText('No file opened yet.')).toBeTruthy();
});
