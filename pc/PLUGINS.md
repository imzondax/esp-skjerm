# Lag en plugin

En plugin er en vanlig nettside på 320 × 240 piksler. PC-en tegner den, ESP32-en viser den og sender trykk tilbake.
Du trenger bare HTML, CSS og litt JavaScript. Du trenger ikke bygge programmet på nytt.

## Kom i gang
1. Trykk **Ny side** til venstre i programmet. Det lager `plugins/90-ny-side-1/index.html` ved siden av `esp-skjerm.exe`.
2. Åpne filen i Notisblokk eller VS Code.
3. Endre noe og lagre. Skjermen oppdateres med en gang.
4. Gi mappen et eget navn, for eksempel `60-kaffe`. Navnet kan bare ha `a-z`, `A-Z`, `0-9`, `-` og `_`.

Nye sider legges nederst i listen. Endre rekkefølgen med pilene.

## Et helt eksempel
Lagre dette som `plugins/60-kaffe/index.html`. Siden teller kopper, viser CPU-bruken og har en knapp for musikk.

```html
<!doctype html>
<html lang="nb">
<meta charset="utf-8">
<style>
  body { margin: 0; width: 320px; height: 240px; box-sizing: border-box; padding: 12px; display: grid; gap: 10px;
         grid-template-rows: 1fr 1fr auto; background: linear-gradient(160deg, #11173a, #090b1a 60%, #0d1436);
         color: #fff; font-family: "Segoe UI", sans-serif; }
  button { border: 1px solid #2f3660; border-radius: 12px; background: linear-gradient(#20264a, #151a33);
           color: inherit; font: 600 22px "Segoe UI", sans-serif; }
  button:active { border-color: #4aa3ff; background: linear-gradient(135deg, #1d4a9c, #4a2f9c); }
  #cpu { color: #979fc6; font-size: 16px; text-align: center; }
</style>

<!-- En knapp som bare siden selv bruker -->
<button id="cup"></button>
<!-- En knapp som styrer PC-en -->
<button data-btn="musikk" data-media="PlayPause">Spill / pause</button>
<div id="cpu"></div>

<script>
  const cup = document.getElementById('cup'), cpu = document.getElementById('cpu');
  const show = () => cup.textContent = `Kaffe: ${localStorage.getItem('kaffe') || 0}`;
  cup.onclick = () => {
    localStorage.setItem('kaffe', Number(localStorage.getItem('kaffe') || 0) + 1);
    show();
  };
  async function update() {
    try {
      const pc = await (await fetch('/api/pc')).json();
      cpu.textContent = `CPU ${Math.round(pc.cpu)} %`;
    } catch {
      cpu.textContent = 'Ingen data';
    }
  }
  show();
  update();
  setInterval(update, 2000);
</script>
</html>
```

## Knapper
| Skriv dette i HTML-en | Da skjer dette |
| --- | --- |
| `data-btn="min_knapp"` | Knappen dukker opp til høyre i programmet, der brukeren velger handling: medietast eller hurtigtast. |
| `data-media="PlayPause"` | Handlingen knappen har til brukeren velger noe annet. Også `Next`, `Previous`, `VolumeUp`, `VolumeDown` og `Mute`. |
| `data-toggle` | Av/på-knapp. `aria-pressed` bytter mellom `true` og `false` for hvert trykk. |
| `aria-label="Navn"` | Navnet i programmet når knappen bare har et ikon. |

- `data-media` og `data-toggle` virker bare sammen med `data-btn`. Hver `data-btn` på siden må ha sitt eget navn.
- En plugin kan ikke bestemme hurtigtaster selv. Det gjør brukeren i programmet.
- Vis at en av/på-knapp er på med CSS: `[aria-pressed=true] { background: #2b86ff; }`. Den teller trykk og vet ikke hva som
  faktisk er på i spillet.
- Vanlige `click` og `pointerdown` virker også, for knapper som bare siden bruker.
- Et langt drag sidelengs (80 piksler) bytter side. Unngå brede glidebrytere.
- Lag knapper på minst 44 × 44 piksler, så de er lette å treffe.

## Data fra PC-en
Hent med `fetch('/api/navn')`. Svaret er JSON.

| Adresse | Innhold | Oppdateres |
| --- | --- | --- |
| `/api/pc` | `cpu` (prosent), `ram_used` og `ram_total` (byte) | hvert sekund |
| `/api/media` | `title`, `artist`, `art` (bilde til `img.src`, eller `null`), `playing`, `position` og `length` (sekunder). Hele svaret er `null` når ingenting spilles. | to ganger i sekundet |
| `/api/sports` | `events`: liste med `category` (`ManUtd`, `Ufc`, `Formula1`), `title`, `subtitle`, `start_time_utc` og `venue` (kan være `null`) | hvert 45. minutt, kan endres |

- Rett etter oppstart kan svaret være 404. Bruk `try`/`catch`, som i eksemplet.
- `new Date(event.start_time_utc)` gir tiden i PC-ens tidssone.
- Du kan også hente fra internett, hvis nettstedet tillater det (CORS). Hent sjelden, og vis noe fornuftig uten nett.
- Trenger du andre data fra PC-en, må de lages i Rust. Se «Ny datakilde» i [README](README.md).

## Godt å vite
- Siden lastes på nytt hver gang den vises. Bruk `localStorage` for det som skal huskes.
- `localStorage` deles av alle plugins, så bruk egne navn. Det kan forsvinne hvis Windows rydder i midlertidige filer.
- Legg bilder og andre filer i samme mappe og bruk vanlige adresser: `<img src="logo.png">`.
- Bare det som endrer seg, sendes til skjermen. Små endringer går raskt, mens animasjoner over hele skjermen hakker.
- Tekst under 13 piksler er vanskelig å lese på skjermen.

## Finn feil
Mens programmet kjører, åpne `http://127.0.0.1:8787/plugins/60-kaffe/` i Chrome og trykk F12 for å se feilmeldinger.
`data-btn`-knappene gjør ingenting der, men resten virker som på skjermen.

## Del pluginen
1. Høyreklikk på mappen og velg **Komprimer til ZIP-fil**.
2. Mottakeren åpner **Innstillinger** nederst til venstre, trykker **Velg zip-fil …** og velger filen.

En zip-fil kan ha flere plugins, hver i sin mappe. Finnes navnet fra før, blir ingenting importert og ingenting overskrevet.

**Sikkerhet:** En plugin kan bruke internett og lese dataene over, for eksempel hva du spiller av. Importer bare fra noen du stoler på.
