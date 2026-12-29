import '@testing-library/jest-dom/vitest';
import { afterEach } from 'vitest';

// Tools remember what was typed in them: each test starts without it.
afterEach(() => localStorage.clear());
