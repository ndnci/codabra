---
layout: home

hero:
  name: 'Codabra'
  text: 'Configuration-driven application generator'
  tagline:
    Write JSON config files — Codabra compiles them into real applications.
  image:
    src: /logo.png
    alt: Codabra

heroActions:
  - theme: brand
    text: Get started
    link: /getting-started/installation
    icon: rocket
  - theme: alt
    text: View on GitHub
    link: https://github.com/ndnci/codabra
    icon: github

features:
  - icon:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0
      0 24 24" fill="none" stroke="currentColor" stroke-width="1.75"
      stroke-linecap="round" stroke-linejoin="round" >  <path d="M4 6a8 3 0 1 0
      16 0a8 3 0 1 0 -16 0" /> <path d="M4 6v6a8 3 0 0 0 16 0v-6" /> <path d="M4
      12v6a8 3 0 0 0 16 0v-6" /> </svg>'
    title: Models
    details:
      Data entities that compile to TypeScript interfaces and your ORM schema
      (Drizzle or Prisma).

  - icon:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0
      0 24 24" fill="none" stroke="currentColor" stroke-width="1.75"
      stroke-linecap="round" stroke-linejoin="round" >  <path d="M3 19a2 2 0 1 0
      4 0a2 2 0 0 0 -4 0" /> <path d="M19 7a2 2 0 1 0 0 -4a2 2 0 0 0 0 4" />
      <path d="M11 19h5.5a3.5 3.5 0 0 0 0 -7h-8a3.5 3.5 0 0 1 0 -7h4.5" />
      </svg>'
    title: Routes
    details:
      HTTP endpoints that compile to Next.js API routes — with voters,
      functions, and events wired in.

  - icon:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0
      0 24 24" fill="none" stroke="currentColor" stroke-width="1.75"
      stroke-linecap="round" stroke-linejoin="round" >  <path d="M5 4h4a1 1 0 0
      1 1 1v6a1 1 0 0 1 -1 1h-4a1 1 0 0 1 -1 -1v-6a1 1 0 0 1 1 -1" /> <path
      d="M5 16h4a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-4a1 1 0 0 1 -1 -1v-2a1 1 0 0 1
      1 -1" /> <path d="M15 12h4a1 1 0 0 1 1 1v6a1 1 0 0 1 -1 1h-4a1 1 0 0 1 -1
      -1v-6a1 1 0 0 1 1 -1" /> <path d="M15 4h4a1 1 0 0 1 1 1v2a1 1 0 0 1 -1
      1h-4a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1" /> </svg>'
    title: Views
    details:
      Declarative UI that compiles to React page components — no hand-written
      boilerplate.

  - icon:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0
      0 24 24" fill="none" stroke="currentColor" stroke-width="1.75"
      stroke-linecap="round" stroke-linejoin="round" >  <path d="M13 3l0 7l6
      0l-8 11l0 -7l-6 0l8 -11" /> </svg>'
    title: Functions & Events
    details:
      Reusable logic blocks and lifecycle hooks like onUserCreated, triggered
      automatically by mutations.

  - icon:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0
      0 24 24" fill="none" stroke="currentColor" stroke-width="1.75"
      stroke-linecap="round" stroke-linejoin="round" >  <path d="M12 3a12 12 0 0
      0 8.5 3a12 12 0 0 1 -8.5 15a12 12 0 0 1 -8.5 -15a12 12 0 0 0 8.5 -3" />
      <path d="M11 11a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M12 12l0 2.5" />
      </svg>'
    title: Voters
    details:
      Authorization rules attached directly to routes, enforced at compile time.

  - icon:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0
      0 24 24" fill="none" stroke="currentColor" stroke-width="1.75"
      stroke-linecap="round" stroke-linejoin="round" >  <path d="M4 7h3a1 1 0 0
      0 1 -1v-1a2 2 0 0 1 4 0v1a1 1 0 0 0 1 1h3a1 1 0 0 1 1 1v3a1 1 0 0 0 1
      1h1a2 2 0 0 1 0 4h-1a1 1 0 0 0 -1 1v3a1 1 0 0 1 -1 1h-3a1 1 0 0 1 -1
      -1v-1a2 2 0 0 0 -4 0v1a1 1 0 0 1 -1 1h-3a1 1 0 0 1 -1 -1v-3a1 1 0 0 1 1
      -1h1a2 2 0 0 0 0 -4h-1a1 1 0 0 1 -1 -1v-3a1 1 0 0 1 1 -1" /> </svg>'
    title: Providers & ORMs
    details:
      Framework adapters (Next.js today, more soon) and database adapters
      (Drizzle, Prisma) you choose at setup.
---
