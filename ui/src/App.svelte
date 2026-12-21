<script lang="ts">
  const appName = __APP_NAME__;
</script>

<main>
  <h1>{appName}</h1>
  <p>No file opened yet.</p>
</main>

<style>
  main {
    display: grid;
    min-height: 100vh;
    place-content: center;
    gap: 0.5rem;
    text-align: center;
  }

  h1,
  p {
    margin: 0;
  }

  p {
    color: var(--text-muted);
  }
</style>
