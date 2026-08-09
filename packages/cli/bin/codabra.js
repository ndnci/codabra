#!/usr/bin/env node
import('../dist/index.js')
  .then(({ main }) => main())
  .catch((error) => {
    const message = error instanceof Error ? error.message : String(error);
    process.stderr.write(`Fatal: ${message}\n`);
    process.exitCode = 1;
  });
