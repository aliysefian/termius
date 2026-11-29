// The built-in protection templates. Each says what to watch, where it usually lives, what has to be true of the host
// for it to apply, and why it matters, in words a person can read. A candidate path is only ever a place to look: the
// host decides whether it exists. A policy made from a template keeps the template's id and version, so a newer
// template never rewrites one a person approved.
import type { CategoryId, Checks, FimSeverity, ProfileId } from "./model";
import { ALL_CHECKS } from "./model";

/** Look inside `dir` for files named like `name` (a shell pattern), no deeper than `depth`. For configs that move. */
export interface DiscoverRule {
  dir: string;
  name: string;
  depth: number;
}

export interface Template {
  id: string;
  version: number;
  category: CategoryId;
  name: string;
  description: string;
  /** Why it matters, shown beside the recommendation. */
  why: string;
  platforms: string[];
  /** Absolute places to look. A trailing slash marks a folder. */
  candidates: string[];
  discover: DiscoverRule[];
  /** A service template applies only with evidence of the service: one of these programs, or one of these paths. */
  evidence: { bins: string[]; paths: string[] } | null;
  severity: FimSeverity;
  intervalSecs: number;
  checks: Checks;
  /** Never download or keep the content of these; the digest is computed on the host. (Every scan works that way.) */
  sensitive: string[];
  /** Folder depth for a folder candidate. */
  depth: number;
  /** Name patterns left out of a folder's listing. */
  exclude: string[];
}

const base = { version: 1, platforms: ["linux"], discover: [] as DiscoverRule[], evidence: null, intervalSecs: 300, checks: ALL_CHECKS, sensitive: [] as string[], depth: 1, exclude: [] as string[] };

export const TEMPLATES: Template[] = [
  {
    ...base,
    id: "linux-account-security",
    category: "account",
    name: "Account Security",
    description: "Detect changes to local accounts and authentication files.",
    why: "These files decide who can log in and with what. A new account or a changed password hash is a common way to keep access after a break-in.",
    candidates: ["/etc/passwd", "/etc/shadow", "/etc/group", "/etc/gshadow"],
    severity: "critical",
    sensitive: ["/etc/shadow", "/etc/gshadow"],
  },
  {
    ...base,
    id: "linux-ssh-security",
    category: "ssh",
    name: "SSH Security",
    description: "Detect changes to SSH server configuration and access.",
    why: "The SSH server's settings and the keys allowed to log in decide who can reach this machine remotely.",
    candidates: ["/etc/ssh/sshd_config", "/etc/ssh/sshd_config.d/", "/root/.ssh/authorized_keys"],
    severity: "critical",
  },
  {
    ...base,
    id: "linux-admin-access",
    category: "admin",
    name: "Administrator Access",
    description: "Monitor sudo and privilege configuration.",
    why: "Who may run commands as root is set here. A new line can hand an account full control.",
    candidates: ["/etc/sudoers", "/etc/sudoers.d/"],
    severity: "critical",
  },
  {
    ...base,
    id: "linux-system-services",
    category: "services",
    name: "System Services",
    description: "Detect service configuration changes.",
    why: "A service definition decides what runs at boot and as whom. A changed or added unit can run attacker code on every start.",
    candidates: ["/etc/systemd/system/", "/etc/systemd/system.conf"],
    severity: "high",
    depth: 2,
  },
  {
    ...base,
    id: "linux-scheduled-tasks",
    category: "cron",
    name: "Scheduled Tasks",
    description: "Monitor cron and scheduled execution configuration.",
    why: "Scheduled jobs run on their own and often as root, so a new entry is a quiet way to come back.",
    candidates: ["/etc/crontab", "/etc/cron.d/", "/etc/cron.hourly/", "/etc/cron.daily/", "/etc/cron.weekly/", "/etc/cron.monthly/", "/var/spool/cron/crontabs/"],
    severity: "high",
  },
  {
    ...base,
    id: "web-nginx",
    category: "web",
    name: "Nginx Configuration",
    description: "Protect Nginx configuration.",
    why: "Nginx settings decide what the site serves and where it sends traffic. Changes can redirect visitors or expose files.",
    candidates: ["/etc/nginx/nginx.conf", "/etc/nginx/conf.d/", "/etc/nginx/sites-available/", "/etc/nginx/sites-enabled/"],
    evidence: { bins: ["nginx"], paths: ["/etc/nginx/"] },
    severity: "high",
  },
  {
    ...base,
    id: "web-apache",
    category: "web",
    name: "Apache Configuration",
    description: "Protect Apache configuration.",
    why: "Apache settings decide what the site serves and how requests are handled. Changes can expose files or add backdoors.",
    candidates: ["/etc/apache2/apache2.conf", "/etc/apache2/sites-available/", "/etc/apache2/conf-available/", "/etc/httpd/conf/httpd.conf", "/etc/httpd/conf.d/"],
    evidence: { bins: ["apache2", "httpd"], paths: ["/etc/apache2/", "/etc/httpd/"] },
    severity: "high",
  },
  {
    ...base,
    id: "database-postgresql",
    category: "database",
    name: "PostgreSQL Configuration",
    description: "Protect PostgreSQL configuration and access rules.",
    why: "The access rules file decides who may connect to the database and from where. The location differs between systems, so it is looked for rather than assumed.",
    candidates: [],
    discover: [
      { dir: "/etc/postgresql", name: "*.conf", depth: 3 },
      { dir: "/var/lib/pgsql", name: "*.conf", depth: 3 },
      { dir: "/var/lib/postgresql", name: "*.conf", depth: 3 },
    ],
    evidence: { bins: ["postgres", "psql", "pg_ctl"], paths: ["/etc/postgresql/", "/var/lib/pgsql/", "/var/lib/postgresql/"] },
    severity: "high",
  },
  {
    ...base,
    id: "database-mysql",
    category: "database",
    name: "MySQL / MariaDB Configuration",
    description: "Protect MySQL or MariaDB configuration.",
    why: "Database settings decide who can connect and how it stores and logs data. Changes can open the server to the network.",
    candidates: ["/etc/mysql/my.cnf", "/etc/mysql/conf.d/", "/etc/mysql/mysql.conf.d/", "/etc/mysql/mariadb.conf.d/", "/etc/my.cnf", "/etc/my.cnf.d/"],
    evidence: { bins: ["mysqld", "mariadbd", "mysql", "mariadb"], paths: ["/etc/mysql/", "/etc/my.cnf"] },
    severity: "high",
  },
  {
    ...base,
    id: "container-docker",
    category: "container",
    name: "Docker Configuration",
    description: "Protect Docker daemon configuration.",
    why: "The daemon's settings decide who can start containers and what they may reach. Changes can weaken the isolation between containers and the host.",
    candidates: ["/etc/docker/daemon.json"],
    evidence: { bins: ["docker", "dockerd"], paths: ["/etc/docker/"] },
    severity: "high",
  },
];

export const CATEGORIES: { id: CategoryId; name: string; description: string }[] = [
  { id: "account", name: "Account Security", description: "Local accounts and authentication files" },
  { id: "ssh", name: "SSH Security", description: "SSH server configuration and access" },
  { id: "admin", name: "Administrator Access", description: "sudo and privilege configuration" },
  { id: "services", name: "System Services", description: "Service configuration" },
  { id: "cron", name: "Scheduled Tasks", description: "cron and scheduled execution" },
  { id: "web", name: "Web Server Configuration", description: "Detected Nginx or Apache configuration" },
  { id: "database", name: "Database Configuration", description: "Detected database configuration" },
  { id: "container", name: "Container Configuration", description: "Docker configuration" },
];

/** Which categories each level proposes. Advanced starts from the recommended set and lets the person add or drop any. */
export const PROFILES: { id: ProfileId; name: string; description: string; categories: CategoryId[] }[] = [
  { id: "essential", name: "Essential", description: "Accounts, SSH and administrator access. The few files whose change matters most.", categories: ["account", "ssh", "admin"] },
  { id: "recommended", name: "Recommended", description: "Essential, plus services, scheduled tasks and the web server, database and Docker configuration found on the host.", categories: ["account", "ssh", "admin", "services", "cron", "web", "database", "container"] },
  { id: "advanced", name: "Advanced", description: "You choose each category, add your own paths and set intervals, severity and limits.", categories: ["account", "ssh", "admin", "services", "cron", "web", "database", "container"] },
];

export const templateById = (id: string) => TEMPLATES.find((t) => t.id === id);
export const categoryName = (id: CategoryId) => CATEGORIES.find((c) => c.id === id)?.name ?? (id === "custom" ? "Custom paths" : id);

/** The shortest and longest a scan interval may be, so no policy scans a host in a tight loop. */
export const MIN_INTERVAL = 60;
export const MAX_INTERVAL = 86_400;
export const clampInterval = (s: number) => Math.min(MAX_INTERVAL, Math.max(MIN_INTERVAL, Math.round(Number.isFinite(s) ? s : 300)));
