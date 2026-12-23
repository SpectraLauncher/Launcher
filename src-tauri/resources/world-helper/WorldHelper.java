import java.io.DataInputStream;
import java.io.IOException;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.Socket;

/**
 * Runs in the same sandbox as the host's game. Windows lets the launcher connect to nothing in
 * there, so this calls the launcher and joins each call with the world or with its voice chat.
 *
 * build.rs compiles it for Java 8, which the oldest games run on. The launcher carries one class.
 */
public class WorldHelper {
    public static void main(String[] args) throws Exception {
        InetAddress here = InetAddress.getByAddress(new byte[] { 127, 0, 0, 1 });
        int launcher = Integer.parseInt(args[0]);
        byte[] key = args[1].getBytes("US-ASCII");
        try {
            // One call always waits for the launcher to need it.
            while (true) {
                Socket call = new Socket(here, launcher);
                call.setTcpNoDelay(true);
                call.getOutputStream().write(key);
                DataInputStream order = new DataInputStream(call.getInputStream());
                int port = order.readUnsignedShort();
                int voice = order.readUnsignedShort();
                start(() -> {
                    if (voice == 0) game(call, new Socket(here, port));
                    else voice(call, connected(here, voice), connected(here, port));
                }, call);
            }
        } catch (IOException e) {
            // The world is not shared any more.
            System.exit(0);
        }
    }

    static void game(Socket call, Socket world) throws Exception {
        world.setTcpNoDelay(true);
        Thread back = start(() -> copy(world, call), world);
        try { copy(call, world); back.join(); } finally { world.close(); }
    }

    static void copy(Socket from, Socket to) throws IOException {
        byte[] bytes = new byte[32 << 10];
        for (int size; (size = from.getInputStream().read(bytes)) > 0;) to.getOutputStream().write(bytes, 0, size);
        to.shutdownOutput();
    }

    /** Passes voice packets for as long as the launcher keeps the call. */
    static void voice(Socket call, DatagramSocket launcher, DatagramSocket game) throws IOException {
        try {
            start(() -> pass(launcher, game), call);
            start(() -> pass(game, launcher), call);
            // Shows the launcher where to send. Java does not send an empty one.
            launcher.send(new DatagramPacket(new byte[1], 1));
            while (call.getInputStream().read() >= 0) { }
        } finally { launcher.close(); game.close(); }
    }

    static void pass(DatagramSocket from, DatagramSocket to) throws InterruptedException {
        byte[] bytes = new byte[65535];
        while (!from.isClosed()) {
            try {
                DatagramPacket packet = new DatagramPacket(bytes, bytes.length);
                from.receive(packet);
                to.send(new DatagramPacket(bytes, packet.getLength()));
            } catch (IOException e) {
                // Nobody listened to an earlier packet.
                Thread.sleep(10);
            }
        }
    }

    static DatagramSocket connected(InetAddress here, int port) throws IOException {
        DatagramSocket socket = new DatagramSocket(0, here);
        socket.connect(here, port);
        return socket;
    }

    /**
     * Does the job aside and hangs up when it is done or fails. AutoCloseable stands for "code
     * that may throw", because an interface of our own would be a second class.
     */
    static Thread start(AutoCloseable job, Socket call) {
        Thread thread = new Thread(() -> {
            try { job.close(); } catch (Exception e) { /* Hung up below. */ } finally { hangUp(call); }
        });
        thread.setDaemon(true);
        thread.start();
        return thread;
    }

    static void hangUp(Socket call) {
        try { call.close(); } catch (IOException e) { }
    }
}
