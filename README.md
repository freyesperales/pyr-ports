# pyr-ports

TUI de control de puertos y procesos — paleta **Cold Fire** (azul → violeta).
Para devs y gente de ciberseguridad con muchos procesos abiertos.

Lista cada socket → **PID → nombre → ruta del binario**, con acciones:

- **Matar** el proceso dueño del puerto (SIGKILL, con confirmación).
- **Bloquear** un puerto temporalmente (iptables DROP, auto-expira y se limpia al salir).
- **Desbloquear** al instante.
- Filtro en vivo, ordenamiento (puerto/pid/nombre/proto), auto-refresh.

Implementación nativa sobre `/proc` (sin dependencias frágiles). Linux puro —
pensado para portarse al daemon de **PyrOS**.

## Build

```bash
bash build.sh          # sincroniza a ~/code y compila en el devShell de Nix
# binario en: ~/code/pyr-ports/target/release/pyr-ports
```

## Uso

```bash
# TUI completa (recomendado con sudo para ver TODOS los PID y poder bloquear):
sudo ~/code/pyr-ports/target/release/pyr-ports

# Modo lista plana (scriptable, sin TUI):
pyr-ports --list
```

### Teclas

| Tecla | Acción |
|-------|--------|
| `↑ ↓` / `j k` | mover · `g`/`G` inicio/fin · `PgUp`/`PgDn` saltar |
| `/` | filtrar (puerto, pid, nombre, ruta, proto) en vivo |
| `s` | ciclar ordenamiento |
| `r` | refrescar · `a` auto-refresh on/off |
| `l` | solo puertos en escucha (oculta TIME_WAIT y efímeros) |
| `x` | matar el proceso seleccionado (confirma con `y`; avisa si es un servicio) |
| `S` | detener el servicio systemd dueño del puerto (lo que `x` no logra cuando reaparece) |
| `b` | bloquear el puerto (pide segundos, Enter = 60) |
| `u` | desbloquear el puerto |
| `q` / `Esc` | salir (limpia los bloqueos activos) |

## Notas / límites

- **Privilegios:** sin root solo ves los PID/rutas de *tus* procesos; los
  sockets de root aparecen con PID `-`. Corre con `sudo` para visibilidad total.
- **Bloqueo de puertos:** usa `iptables` (preferido) o `nftables` como fallback,
  con root. Si ninguno está, la app sigue funcionando (lista/mata) y muestra un
  error claro al intentar bloquear.
- **WSL vs Windows:** dentro de WSL ves los puertos de WSL, no los del host
  Windows. Para procesos de dev que corren en WSL (node, python, daemons) es
  justo lo que quieres.
