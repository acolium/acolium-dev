function run(){let s=0;for(let i=0;i<20000;i++){try{if(i&1)throw new Error('x'+i);s++;}catch(e){s+=e.message.length;}}return s;}run()
