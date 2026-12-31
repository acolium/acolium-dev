function run(){let h=null;for(let i=0;i<100000;i++)h={v:i,next:h};let s=0;for(let n=h;n;n=n.next)s+=n.v;globalThis.held=h;return s;}run()
