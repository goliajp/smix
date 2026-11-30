// Run on an emulator as the shell user, through app_process, for the few
// system calls the shell has the permission for but no command reaches.
//
//   CLASSPATH=<this dex> app_process /system/bin SmixShell always-finish 1|0
//
// Built into smix-shell.dex by scripts/dev/build-shell-dex.sh.

public final class SmixShell {
    public static void main(String[] args) throws Exception {
        if (args.length == 2 && args[0].equals("always-finish")) {
            // what Developer options' "Don't keep activities" calls: the
            // setting alone is read only when the system starts
            Object am = Class.forName("android.app.ActivityManager")
                    .getMethod("getService")
                    .invoke(null);
            am.getClass()
                    .getMethod("setAlwaysFinish", boolean.class)
                    .invoke(am, args[1].equals("1"));
            System.out.println("OK");
            return;
        }
        System.out.println("KO: usage: SmixShell always-finish 1|0");
        System.exit(2);
    }
}
