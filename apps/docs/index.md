---
layout: home

hero:
  name: 'Codabra'
  text: 'One specification, every language'
  tagline:
    Describe your application once in YAML; Codabra generates it in Go, Node.js,
    Next.js, PHP or Symfony.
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
      Typed fields, validation rules and relations, stored in SQLite with a
      schema that follows the specification at each start.

  - icon:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0
      0 24 24" fill="none" stroke="currentColor" stroke-width="1.75"
      stroke-linecap="round" stroke-linejoin="round" >  <path d="M3 19a2 2 0 1 0
      4 0a2 2 0 0 0 -4 0" /> <path d="M19 7a2 2 0 1 0 0 -4a2 2 0 0 0 0 4" />
      <path d="M11 19h5.5a3.5 3.5 0 0 0 0 -7h-8a3.5 3.5 0 0 1 0 -7h4.5" />
      </svg>'
    title: Endpoints
    details:
      CRUD resources and custom endpoints, with the same HTTP behaviour in every
      language, proven by one conformance suite.

  - icon:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0
      0 24 24" fill="none" stroke="currentColor" stroke-width="1.75"
      stroke-linecap="round" stroke-linejoin="round" >  <path d="M5 4h4a1 1 0 0
      1 1 1v6a1 1 0 0 1 -1 1h-4a1 1 0 0 1 -1 -1v-6a1 1 0 0 1 1 -1" /> <path
      d="M5 16h4a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-4a1 1 0 0 1 -1 -1v-2a1 1 0 0 1
      1 -1" /> <path d="M15 12h4a1 1 0 0 1 1 1v6a1 1 0 0 1 -1 1h-4a1 1 0 0 1 -1
      -1v-6a1 1 0 0 1 1 -1" /> <path d="M15 4h4a1 1 0 0 1 1 1v2a1 1 0 0 1 -1
      1h-4a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1" /> </svg>'
    title: Target packs
    details:
      Each language is a pack of templates and a manifest, pinned to the latest
      releases and kept current every week.

  - icon:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0
      0 24 24" fill="none" stroke="currentColor" stroke-width="1.75"
      stroke-linecap="round" stroke-linejoin="round" >  <path d="M13 3l0 7l6
      0l-8 11l0 -7l-6 0l8 -11" /> </svg>'
    title: Functions & Events
    details:
      Application logic as typed steps and expressions, run by endpoints or when
      records are created, updated or deleted.

  - icon:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0
      0 24 24" fill="none" stroke="currentColor" stroke-width="1.75"
      stroke-linecap="round" stroke-linejoin="round" >  <path d="M12 3a12 12 0 0
      0 8.5 3a12 12 0 0 1 -8.5 15a12 12 0 0 1 -8.5 -15a12 12 0 0 0 8.5 -3" />
      <path d="M11 11a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M12 12l0 2.5" />
      </svg>'
    title: Policies
    details:
      Authentication with Argon2id and bearer sessions, and rules for who may
      read, create, update or delete each record.

  - icon:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0
      0 24 24" fill="none" stroke="currentColor" stroke-width="1.75"
      stroke-linecap="round" stroke-linejoin="round" >  <path d="M4 7h3a1 1 0 0
      0 1 -1v-1a2 2 0 0 1 4 0v1a1 1 0 0 0 1 1h3a1 1 0 0 1 1 1v3a1 1 0 0 0 1
      1h1a2 2 0 0 1 0 4h-1a1 1 0 0 0 -1 1v3a1 1 0 0 1 -1 1h-3a1 1 0 0 1 -1
      -1v-1a2 2 0 0 0 -4 0v1a1 1 0 0 1 -1 1h-3a1 1 0 0 1 -1 -1v-3a1 1 0 0 1 1
      -1h1a2 2 0 0 0 0 -4h-1a1 1 0 0 1 -1 -1v-3a1 1 0 0 1 1 -1" /> </svg>'
    title: One binary
    details:
      A static Rust binary, with no Node.js needed; regenerating removes the
      files that are no longer produced.
---
